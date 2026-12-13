//! The Vulkan instance, device and queue on a GPU that imports dmabufs, and the read-back of
//! a dmabuf through them: imported as an image with its DRM format modifier, copied into
//! host memory, packed into RGBA rows.
//!
//! Every Vulkan call is `unsafe`: this module allows `unsafe` code, each block saying why it
//! holds. Objects are made and destroyed on the backend's one device, from one thread at a
//! time (`&mut self`).
#![allow(unsafe_code)]

use std::ffi::CStr;
use std::os::fd::{AsRawFd, BorrowedFd, IntoRawFd};
use std::path::{Path, PathBuf};

use ash::vk;
use ash::vk::TaggedStructure as _;
use waycast_core::{DmabufLayout, GpuBackend, Position, Region};

use crate::error::vulkan;
use crate::{Error, format};

#[cfg(test)]
mod tests;

/// The device extensions a dmabuf import needs.
const EXTENSIONS: [&CStr; 4] = [
    ash::khr::external_memory_fd::NAME,
    ash::ext::external_memory_dma_buf::NAME,
    ash::ext::image_drm_format_modifier::NAME,
    ash::ext::queue_family_foreign::NAME,
];

/// Reads back dmabufs on the GPU through Vulkan.
pub struct VulkanBackend {
    _entry: ash::Entry,
    instance: ash::Instance,
    device: ash::Device,
    memory_fd: ash::khr::external_memory_fd::Device,
    memory: vk::PhysicalDeviceMemoryProperties,
    family: u32,
    queue: vk::Queue,
    pool: vk::CommandPool,
    commands: vk::CommandBuffer,
    fence: vk::Fence,
    render_node: Option<PathBuf>,
}

impl std::fmt::Debug for VulkanBackend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VulkanBackend")
            .field("family", &self.family)
            .field("render_node", &self.render_node)
            .finish_non_exhaustive()
    }
}

/// A device number, as `(major, minor)`.
type DeviceNumber = (i64, i64);

/// A render node's device number.
fn device_number(node: &Path) -> Result<DeviceNumber, Error> {
    use std::os::unix::fs::MetadataExt;
    let rdev = std::fs::metadata(node)
        .map_err(|e| Error::NoDevice(format!(" at {}: {e}", node.display())))?
        .rdev();
    // glibc's `major` and `minor`.
    let major = ((rdev >> 32) & 0xffff_f000) | ((rdev >> 8) & 0x0000_0fff);
    let minor = ((rdev >> 12) & 0xffff_ff00) | (rdev & 0x0000_00ff);
    Ok((major as i64, minor as i64))
}

/// The render node in `/dev/dri` numbered `number`.
fn render_node_path(number: DeviceNumber) -> Option<PathBuf> {
    std::fs::read_dir("/dev/dri")
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("renderD"))
        })
        .find(|path| device_number(path).is_ok_and(|n| n == number))
}

impl VulkanBackend {
    /// A backend on the first GPU that imports dmabufs.
    ///
    /// # Errors
    ///
    /// [`Error::Loader`] without the Vulkan loader; [`Error::NoDevice`] without such a GPU;
    /// [`Error::Vulkan`] when a call fails.
    pub fn new() -> Result<Self, Error> {
        Self::make(None)
    }

    /// A backend on the GPU behind `node` (a DRM render node, `/dev/dri/renderD128`): the
    /// one that made the buffers.
    ///
    /// # Errors
    ///
    /// As [`VulkanBackend::new`]; [`Error::NoDevice`] when no GPU is behind `node` or it
    /// can't import dmabufs.
    pub fn for_render_node(node: &Path) -> Result<Self, Error> {
        Self::make(Some(device_number(node)?))
    }

    /// The render node of the GPU this backend is on, when Vulkan names it
    /// (`VK_EXT_physical_device_drm`) and it is in `/dev/dri`.
    pub fn render_node(&self) -> Option<&Path> {
        self.render_node.as_deref()
    }

    fn make(node: Option<(i64, i64)>) -> Result<Self, Error> {
        // SAFETY: loading the Vulkan loader runs its initialisation, which is sound to run
        // from any thread.
        let entry = unsafe { ash::Entry::load() }.map_err(|e| Error::Loader(e.to_string()))?;
        let app = vk::ApplicationInfo::default()
            .application_name(c"waycast")
            .api_version(vk::API_VERSION_1_2);
        // SAFETY: the create info and what it points to live through the call.
        let instance = unsafe {
            entry.create_instance(
                &vk::InstanceCreateInfo::default().application_info(&app),
                None,
            )
        }
        .map_err(vulkan("vkCreateInstance"))?;
        match Self::on_instance(entry, instance.clone(), node) {
            Ok(backend) => Ok(backend),
            Err(e) => {
                // SAFETY: nothing made from the instance is left.
                unsafe { instance.destroy_instance(None) };
                Err(e)
            }
        }
    }

    /// The physical device to use, a queue family on it with transfers, and its render
    /// node's device number when Vulkan names it.
    fn pick(
        instance: &ash::Instance,
        node: Option<(i64, i64)>,
    ) -> Result<(vk::PhysicalDevice, u32, Option<DeviceNumber>), Error> {
        // SAFETY: the instance is alive.
        let devices = unsafe { instance.enumerate_physical_devices() }
            .map_err(vulkan("vkEnumeratePhysicalDevices"))?;
        for device in devices {
            // SAFETY: `device` came from this instance.
            let Ok(extensions) =
                (unsafe { instance.enumerate_device_extension_properties(device) })
            else {
                continue;
            };
            let has = |name: &CStr| {
                extensions
                    .iter()
                    .any(|e| e.extension_name_as_c_str() == Ok(name))
            };
            if !EXTENSIONS.iter().all(|name| has(name)) {
                continue;
            }
            let render = has(ash::ext::physical_device_drm::NAME)
                .then(|| {
                    let mut drm = vk::PhysicalDeviceDrmPropertiesEXT::default();
                    let mut properties = vk::PhysicalDeviceProperties2::default().push(&mut drm);
                    // SAFETY: `device` came from this instance; the chain lives through the
                    // call.
                    unsafe { instance.get_physical_device_properties2(device, &mut properties) };
                    (drm.has_render != vk::FALSE).then_some((drm.render_major, drm.render_minor))
                })
                .flatten();
            if node.is_some() && render != node {
                continue;
            }
            // SAFETY: `device` came from this instance.
            let families = unsafe { instance.get_physical_device_queue_family_properties(device) };
            let transfer =
                vk::QueueFlags::TRANSFER | vk::QueueFlags::GRAPHICS | vk::QueueFlags::COMPUTE;
            if let Some(family) = families
                .iter()
                .position(|f| f.queue_flags.intersects(transfer) && f.queue_count > 0)
            {
                return Ok((device, family as u32, render));
            }
        }
        Err(Error::NoDevice(match node {
            Some((major, minor)) => format!(" behind the render node {major}:{minor}"),
            None => String::new(),
        }))
    }

    fn on_instance(
        entry: ash::Entry,
        instance: ash::Instance,
        node: Option<(i64, i64)>,
    ) -> Result<Self, Error> {
        let (physical, family, render) = Self::pick(&instance, node)?;
        let priorities = [1.0];
        let queues = [vk::DeviceQueueCreateInfo::default()
            .queue_family_index(family)
            .queue_priorities(&priorities)];
        let names = EXTENSIONS.map(CStr::as_ptr);
        // SAFETY: `physical` came from the instance; the create info and what it points to
        // live through the call.
        let device = unsafe {
            instance.create_device(
                physical,
                &vk::DeviceCreateInfo::default()
                    .queue_create_infos(&queues)
                    .enabled_extension_names(&names),
                None,
            )
        }
        .map_err(vulkan("vkCreateDevice"))?;
        // SAFETY: as above, on the device just made.
        let made = unsafe {
            let memory = instance.get_physical_device_memory_properties(physical);
            let queue = device.get_device_queue(family, 0);
            device
                .create_command_pool(
                    &vk::CommandPoolCreateInfo::default()
                        .queue_family_index(family)
                        .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER),
                    None,
                )
                .map_err(vulkan("vkCreateCommandPool"))
                .and_then(|pool| {
                    let commands = device.allocate_command_buffers(
                        &vk::CommandBufferAllocateInfo::default()
                            .command_pool(pool)
                            .level(vk::CommandBufferLevel::PRIMARY)
                            .command_buffer_count(1),
                    );
                    let fence = device.create_fence(&vk::FenceCreateInfo::default(), None);
                    match (commands, fence) {
                        (Ok(commands), Ok(fence)) => Ok((memory, queue, pool, commands[0], fence)),
                        (commands, fence) => {
                            if let Ok(fence) = fence {
                                device.destroy_fence(fence, None);
                            }
                            device.destroy_command_pool(pool, None);
                            Err(commands.err().map_or_else(
                                || vulkan("vkCreateFence")(vk::Result::ERROR_UNKNOWN),
                                |e| vulkan("vkAllocateCommandBuffers")(e),
                            ))
                        }
                    }
                })
        };
        let (memory, queue, pool, commands, fence) = match made {
            Ok(made) => made,
            Err(e) => {
                // SAFETY: nothing else was made on the device.
                unsafe { device.destroy_device(None) };
                return Err(e);
            }
        };
        let memory_fd = ash::khr::external_memory_fd::Device::load(&instance, &device);
        Ok(Self {
            _entry: entry,
            instance,
            device,
            memory_fd,
            memory,
            family,
            queue,
            pool,
            commands,
            fence,
            render_node: render.and_then(render_node_path),
        })
    }

    /// A memory type among `bits` with `flags`.
    fn memory_type(&self, bits: u32, flags: vk::MemoryPropertyFlags) -> Option<u32> {
        (0..self.memory.memory_type_count).find(|&i| {
            bits & (1 << i) != 0
                && self.memory.memory_types[i as usize]
                    .property_flags
                    .contains(flags)
        })
    }
}

impl Drop for VulkanBackend {
    fn drop(&mut self) {
        // SAFETY: the device is idle once waited on; everything is destroyed child first.
        unsafe {
            let _ = self.device.device_wait_idle();
            self.device.destroy_fence(self.fence, None);
            self.device.destroy_command_pool(self.pool, None);
            self.device.destroy_device(None);
            self.instance.destroy_instance(None);
        }
    }
}

/// The Vulkan objects of one read-back, destroyed on drop.
struct Objects<'a> {
    device: &'a ash::Device,
    image: vk::Image,
    image_memory: vk::DeviceMemory,
    buffer: vk::Buffer,
    buffer_memory: vk::DeviceMemory,
}

impl Drop for Objects<'_> {
    fn drop(&mut self) {
        // SAFETY: the read-back waited for the GPU before these go; null handles are
        // ignored by the destroy calls.
        unsafe {
            self.device.destroy_buffer(self.buffer, None);
            self.device.free_memory(self.buffer_memory, None);
            self.device.destroy_image(self.image, None);
            self.device.free_memory(self.image_memory, None);
        }
    }
}

impl GpuBackend for VulkanBackend {
    type Error = Error;

    fn read_back(
        &mut self,
        layout: &DmabufLayout,
        fds: &[BorrowedFd<'_>],
        crop: Option<Region>,
        out: &mut Vec<u8>,
    ) -> Result<(), Error> {
        let crop = crop.unwrap_or(Region {
            position: Position::default(),
            size: layout.size,
        });
        let fits = crop.position.x >= 0
            && crop.position.y >= 0
            && crop.position.x as u32 + crop.size.width <= layout.size.width
            && crop.position.y as u32 + crop.size.height <= layout.size.height;
        if !fits {
            return Err(Error::Crop {
                width: layout.size.width,
                height: layout.size.height,
            });
        }
        let read = format::read(layout.fourcc)?;
        let ([plane], [fd, ..]) = (layout.planes.as_slice(), fds) else {
            return Err(Error::Planes {
                planes: layout.planes.len(),
                fds: fds.len(),
            });
        };
        let device = &self.device;
        let mut objects = Objects {
            device,
            image: vk::Image::null(),
            image_memory: vk::DeviceMemory::null(),
            buffer: vk::Buffer::null(),
            buffer_memory: vk::DeviceMemory::null(),
        };

        // The dmabuf as an image with its modifier and its plane's offset and stride.
        let planes = [vk::SubresourceLayout::default()
            .offset(u64::from(plane.offset))
            .row_pitch(u64::from(plane.stride))];
        let mut modifier = vk::ImageDrmFormatModifierExplicitCreateInfoEXT::default()
            .drm_format_modifier(layout.modifier)
            .plane_layouts(&planes);
        let mut external = vk::ExternalMemoryImageCreateInfo::default()
            .handle_types(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT);
        let image_info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(read.format)
            .extent(vk::Extent3D {
                width: layout.size.width,
                height: layout.size.height,
                depth: 1,
            })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT)
            .usage(vk::ImageUsageFlags::TRANSFER_SRC)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .push(&mut external)
            .push(&mut modifier);
        // SAFETY: the create info chain lives through the call.
        objects.image =
            unsafe { device.create_image(&image_info, None) }.map_err(vulkan("vkCreateImage"))?;

        // Its memory: the dmabuf, imported from a duplicate of its fd.
        let mut fd_properties = vk::MemoryFdPropertiesKHR::default();
        // SAFETY: `fd` is an open dmabuf for the call.
        unsafe {
            self.memory_fd.get_memory_fd_properties(
                vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT,
                fd.as_raw_fd(),
                &mut fd_properties,
            )
        }
        .map_err(vulkan("vkGetMemoryFdPropertiesKHR"))?;
        // SAFETY: the image is alive.
        let requirements = unsafe { device.get_image_memory_requirements(objects.image) };
        let kind = self
            .memory_type(
                requirements.memory_type_bits & fd_properties.memory_type_bits,
                vk::MemoryPropertyFlags::empty(),
            )
            .ok_or(Error::Memory("the dmabuf"))?;
        let owned = fd.try_clone_to_owned().map_err(|e| Error::Vulkan {
            call: "dup",
            result: e.to_string(),
        })?;
        let raw = owned.into_raw_fd();
        let mut import = vk::ImportMemoryFdInfoKHR::default()
            .handle_type(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT)
            .fd(raw);
        let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(objects.image);
        let allocate = vk::MemoryAllocateInfo::default()
            .allocation_size(requirements.size)
            .memory_type_index(kind)
            .push(&mut import)
            .push(&mut dedicated);
        // SAFETY: the chain lives through the call; on success Vulkan owns `raw`.
        match unsafe { device.allocate_memory(&allocate, None) } {
            Ok(memory) => objects.image_memory = memory,
            Err(e) => {
                // SAFETY: the import failed, so `raw` is still ours to close.
                drop(unsafe { <std::os::fd::OwnedFd as std::os::fd::FromRawFd>::from_raw_fd(raw) });
                return Err(vulkan("vkAllocateMemory")(e));
            }
        }
        // SAFETY: the memory was made for this image.
        unsafe { device.bind_image_memory(objects.image, objects.image_memory, 0) }
            .map_err(vulkan("vkBindImageMemory"))?;

        // A buffer in host memory for the crop, packed.
        let (width, height) = (crop.size.width, crop.size.height);
        let size = u64::from(width) * u64::from(height) * 4;
        // SAFETY: the create info lives through the call.
        objects.buffer = unsafe {
            device.create_buffer(
                &vk::BufferCreateInfo::default()
                    .size(size.max(4))
                    .usage(vk::BufferUsageFlags::TRANSFER_DST)
                    .sharing_mode(vk::SharingMode::EXCLUSIVE),
                None,
            )
        }
        .map_err(vulkan("vkCreateBuffer"))?;
        // SAFETY: the buffer is alive.
        let requirements = unsafe { device.get_buffer_memory_requirements(objects.buffer) };
        let kind = self
            .memory_type(
                requirements.memory_type_bits,
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            )
            .ok_or(Error::Memory("the host copy"))?;
        // SAFETY: the allocate info lives through the call; the memory is bound to the
        // buffer it was sized for.
        unsafe {
            objects.buffer_memory = device
                .allocate_memory(
                    &vk::MemoryAllocateInfo::default()
                        .allocation_size(requirements.size)
                        .memory_type_index(kind),
                    None,
                )
                .map_err(vulkan("vkAllocateMemory"))?;
            device
                .bind_buffer_memory(objects.buffer, objects.buffer_memory, 0)
                .map_err(vulkan("vkBindBufferMemory"))?;
        }

        // Take the image from the compositor's GPU queue (foreign), copy the crop.
        let color = vk::ImageSubresourceRange::default()
            .aspect_mask(vk::ImageAspectFlags::COLOR)
            .level_count(1)
            .layer_count(1);
        let acquire = vk::ImageMemoryBarrier::default()
            .src_access_mask(vk::AccessFlags::empty())
            .dst_access_mask(vk::AccessFlags::TRANSFER_READ)
            .old_layout(vk::ImageLayout::GENERAL)
            .new_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_FOREIGN_EXT)
            .dst_queue_family_index(self.family)
            .image(objects.image)
            .subresource_range(color);
        let region = vk::BufferImageCopy::default()
            .image_subresource(
                vk::ImageSubresourceLayers::default()
                    .aspect_mask(vk::ImageAspectFlags::COLOR)
                    .layer_count(1),
            )
            .image_offset(vk::Offset3D {
                x: crop.position.x,
                y: crop.position.y,
                z: 0,
            })
            .image_extent(vk::Extent3D {
                width,
                height,
                depth: 1,
            });
        // SAFETY: the command buffer is ours and not in use (the last submit was waited
        // on); every handle recorded is alive until the fence below signals.
        unsafe {
            device
                .reset_command_buffer(self.commands, vk::CommandBufferResetFlags::empty())
                .map_err(vulkan("vkResetCommandBuffer"))?;
            device
                .begin_command_buffer(
                    self.commands,
                    &vk::CommandBufferBeginInfo::default()
                        .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
                )
                .map_err(vulkan("vkBeginCommandBuffer"))?;
            device.cmd_pipeline_barrier(
                self.commands,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[acquire],
            );
            device.cmd_copy_image_to_buffer(
                self.commands,
                objects.image,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                objects.buffer,
                &[region],
            );
            device
                .end_command_buffer(self.commands)
                .map_err(vulkan("vkEndCommandBuffer"))?;
            let commands = [self.commands];
            device
                .queue_submit(
                    self.queue,
                    &[vk::SubmitInfo::default().command_buffers(&commands)],
                    self.fence,
                )
                .map_err(vulkan("vkQueueSubmit"))?;
            let waited = device.wait_for_fences(&[self.fence], true, u64::MAX);
            let reset = device.reset_fences(&[self.fence]);
            waited.map_err(vulkan("vkWaitForFences"))?;
            reset.map_err(vulkan("vkResetFences"))?;
        }

        // Out of host memory, packed into RGBA rows.
        let len = size as usize;
        out.clear();
        out.reserve(len);
        // SAFETY: the memory is host-visible and coherent, `len` bytes long at least, and
        // the GPU is done writing it (the fence signalled); unmapped before it is freed.
        unsafe {
            let mapped = device
                .map_memory(
                    objects.buffer_memory,
                    0,
                    size.max(4),
                    vk::MemoryMapFlags::empty(),
                )
                .map_err(vulkan("vkMapMemory"))?;
            out.extend_from_slice(std::slice::from_raw_parts(mapped.cast::<u8>(), len));
            device.unmap_memory(objects.buffer_memory);
        }
        format::to_rgba(out, read);
        drop(objects);
        Ok(())
    }
}
