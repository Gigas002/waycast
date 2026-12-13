use super::*;

fn region(x: i32, y: i32, width: u32, height: u32) -> Region {
    Region {
        position: Position { x, y },
        size: Size { width, height },
    }
}

fn output(transform: Transform, logical: Region) -> OutputInfo {
    OutputInfo {
        name: "DP-1".into(),
        description: String::new(),
        transform,
        scale: 1,
        physical_size: Size::default(),
        logical_region: LogicalRegion { inner: logical },
    }
}

#[test]
fn a_region_on_a_plain_output_is_the_same_pixels() {
    let out = output(Transform::Normal, region(100, 0, 1280, 720));
    let r = LogicalRegion {
        inner: region(110, 20, 30, 40),
    };
    assert_eq!(
        buffer_crop(&out, r, Size::from((1280, 720))),
        Some(region(10, 20, 30, 40))
    );
}

#[test]
fn a_region_missing_the_output_is_none() {
    let out = output(Transform::Normal, region(0, 0, 1280, 720));
    let r = LogicalRegion {
        inner: region(2000, 0, 10, 10),
    };
    assert_eq!(buffer_crop(&out, r, Size::from((1280, 720))), None);
}

#[test]
fn a_region_on_a_scaled_output_is_in_buffer_pixels() {
    let out = output(Transform::Normal, region(0, 0, 640, 360));
    let r = LogicalRegion {
        inner: region(10, 20, 30, 40),
    };
    assert_eq!(
        buffer_crop(&out, r, Size::from((1280, 720))),
        Some(region(20, 40, 60, 80))
    );
}

#[test]
fn every_turn_maps_the_region_back_onto_the_same_pixels() {
    // A 4x2 buffer; the region is the turned image's top-left pixel only. Turning the
    // buffer pixel it maps back to must land on that same pixel.
    let size = Size::from((4, 2));
    for transform in [
        Transform::Normal,
        Transform::Rotate90,
        Transform::Rotate180,
        Transform::Rotate270,
        Transform::Flipped,
        Transform::Flipped90,
        Transform::Flipped180,
        Transform::Flipped270,
    ] {
        let turned = transform.rotated_size(size);
        for (x, y) in [(0, 0), (turned.width - 1, 0), (1, turned.height - 1)] {
            let back = unturn(transform, region(x as i32, y as i32, 1, 1), size);
            assert_eq!(back.size, Size::from((1, 1)), "{transform:?}");
            let (u, v) = (back.position.x as u32, back.position.y as u32);
            assert_eq!(transform.map_pixel(u, v, size), (x, y), "{transform:?}");
        }
    }
}

#[test]
fn a_quarter_turn_swaps_the_region_s_sides() {
    let size = Size::from((4, 2));
    let back = unturn(Transform::Rotate90, region(0, 0, 2, 3), size);
    assert_eq!(back.size, Size::from((3, 2)));
}

fn shm(width: u32, height: u32, stride: u32) -> ShmLayout {
    ShmLayout {
        size: Size::from((width, height)),
        stride,
        format: PixelFormat::Xrgb8888,
    }
}

#[test]
fn rows_drop_the_stride_padding() {
    // 2x2 pixels, 12-byte rows: 4 bytes of padding each.
    let data: Vec<u8> = (0..24).collect();
    let rows: Vec<&[u8]> = rows(&data, &shm(2, 2, 12), None).unwrap().collect();
    assert_eq!(rows, [&data[0..8], &data[12..20]]);
}

#[test]
fn rows_keep_only_the_crop() {
    let data: Vec<u8> = (0..48).collect();
    let rows: Vec<&[u8]> = rows(&data, &shm(4, 3, 16), Some(region(1, 1, 2, 2)))
        .unwrap()
        .collect();
    assert_eq!(rows, [&data[20..28], &data[36..44]]);
}

#[test]
fn short_data_or_a_crop_past_the_row_is_none() {
    let data = [0u8; 19]; // the last row ends at byte 20
    assert!(rows(&data, &shm(2, 2, 12), None).is_none());
    let data = [0u8; 48];
    assert!(rows(&data, &shm(4, 3, 16), Some(region(3, 0, 2, 1))).is_none());
}
