# The crates

Every crate, what it owns and what it may depend on. This is a rule: a change to it needs a
reason and the user's agreement, and lands here first. `scripts/check_crates.py` (the
`crates` gate) checks every manifest against it. The layers and why they exist:
[ARCHITECTURE.md](../docs/ARCHITECTURE.md) §1 and §14.

## Names

A crate is named `<family>-<layer>`; a bare `<family>` is a binary. No `lib` prefix. Each
crate sits in `crates/<name>/`.

| Suffix | Layer |
| ------ | ----- |
| `-core` | Domain: types, rules and ports; no IO |
| `-wayland`, `-kwin`, `-egl`, `-vulkan`, `-pipewire` | Platform: one system interface each |
| `-gui-ui` | Design system: drawing from plain values |
| `-app` | Use case: the library other programs embed |
| *(none)* | Binary: command line, config, output |

A family has a crate for a layer only when it has code for that layer.

## Dependency rules

1. Inside a family, dependencies point down: binary → `-app` → `-gui-ui` and platform
   crates → `-core`. A binary depends on its `-app` only.
2. Code is never duplicated. Across families, a crate may use the `waycapture` crates,
   which hold everything the families share; nothing else.
3. Everything optional sits behind a Cargo feature, and a crate depends on another with
   `default-features = false` and only the features it needs: `waysip` uses `waycapture-*`
   without any capture code.
4. Binaries never depend on each other; they combine through the shell:
   `wayshot -G "$(waysip)"`, `wayfreeze -- sh -c 'wayshot -G "$(waysip)"'`,
   `waypicker "$(waysip -p)"`.
5. Ports, the traits platform crates implement, live in the family's `-core`.
6. Wayland: standard protocols (`wayland`, `wp`, `xdg`, `ext`) only, with no wlr
   fallback. A wlr protocol is used only where no standard one exists: layer-shell
   (`wayfreeze-wayland`, `waysip-wayland`); in tests only, wlr virtual-pointer and
   virtual-keyboard-v1 from `wayland-protocols-misc` (`waysip-wayland`'s `testing`).
7. A compositor's own API is used only where it offers no standard one, behind a feature
   named after it: KDE's `kwin` (`waycapture-kwin`, and `zkde_screencast` in
   `waycast-wayland`).

## The graph

Arrows point from a crate to what it may depend on.

```mermaid
flowchart TD
    waycast --> waycast_app
    waycast_app --> waycast_core
    waycast_app --> waycast_wayland
    waycast_app --> waycast_egl
    waycast_app --> waycast_vulkan
    waycast_app --> waycast_pipewire
    waycast_wayland --> waycast_core
    waycast_wayland --> waycapture_wayland
    waycast_egl --> waycast_core
    waycast_vulkan --> waycast_core
    waycast_pipewire --> waycast_core
    waycast_core --> waycapture_core
```

## Who owns what

| Crate | Owns | Never |
| ----- | ---- | ----- |
| `waycast-core` | Stream parameters (fps, region, pixel format), frame pacing, dmabuf frame descriptions, format mapping; the GPU backend and frame sink ports | IO, Wayland, GPU APIs |
| `waycast-wayland` | The continuous capture session and damage; asks for dmabufs to pass on, or shm / linear dmabufs the CPU reads directly; with `kwin`, KWin's `zkde_screencast_unstable_v1`, whose PipeWire stream is passed on as it is | GPU APIs, PipeWire |
| `waycast-egl` | The GPU backend port on EGL/GL, only where a frame needs a GPU: tiled or compressed dmabufs to read back, scaling, conversion, the cursor. An EGL display on the render node (GBM or surfaceless), GL entry points loaded through EGL | Wayland, Vulkan, GL bindings crates |
| `waycast-vulkan` | The GPU backend port on Vulkan, for the same cases as `waycast-egl` | Wayland, EGL |
| `waycast-pipewire` | The frame sink port on PipeWire: publishes a stream, passing the compositor's dmabufs through untouched | Wayland, D-Bus, GPU APIs |
| `waycast-app` | The session loop: frames from the capture session, through a GPU backend, to a sink, through a GPU backend only when a frame needs one; `egl`, `vulkan` and `pipewire` are features, `egl` and `vulkan` off by default | CLI |
| `waycast` | CLI; raw frames to stdout; with `pipewire`, `--pipewire` prints the stream's node id and streams until stopped | D-Bus, portals, video encoding |

waycast keeps GPU code to a minimum: PipeWire gets the dmabufs as they are, stdout reads
shm or linear dmabufs, and a GPU backend is used only for what neither covers. Shared plain
data of `waycast-egl` and `waycast-vulkan` lives in `waycast-core`. A portal
backend drives `waycast --pipewire` from a script and passes the node id on.

The `waycapture-*` crates live in their own repository, https://github.com/gigas002/waycapture, and come in as a git
dependency on its `master` branch (pinned by `Cargo.lock`): the graph and the table
name them, and the `crates` gate checks their use like a workspace crate's.


## Licenses

Each crate has its own license, set in its `Cargo.toml` (never inherited from the
workspace) and shipped as `LICENSE` in its folder, so it can move to its own repository.

- A crate takes the license of the code it came from: libwayshot's BSD-2-Clause, wayshot's
  GPL-3.0-or-later, waysip's MIT.
- Code under different permissive licenses in one crate: all of them, as an SPDX `AND`
  expression (`BSD-2-Clause AND MIT`), with every text shipped.
- Copyleft wins: a crate containing GPL code, or depending on a GPL library, is
  GPL-3.0-or-later.
- New code takes its family's license.

| Crate | License | From |
| ----- | ------- | ---- |
| `waycast-*` | BSD-2-Clause | libwayshot's screencast and EGL; new crates of the family |

## The rules

<!-- crates:begin -->
| Crate | Depends on | Tests also use | Restricted dependencies |
| ----- | ---------- | -------------- | ----------------------- |
| `waycast-core` | `waycapture-core` |  |  |
| `waycast-wayland` | `waycast-core`, `waycapture-wayland` | `waycapture-wayland` | `smithay-client-toolkit`, `wayland-client`, `wayland-protocols`, `wayland-protocols-plasma` |
| `waycast-egl` | `waycast-core` |  | `r-egl` |
| `waycast-vulkan` | `waycast-core` |  | `ash` |
| `waycast-pipewire` | `waycast-core` |  | `pipewire` |
| `waycast-app` | `waycast-core`, `waycast-wayland`, `waycast-egl`, `waycast-vulkan`, `waycast-pipewire` |  |  |
| `waycast` | `waycast-app` | `waycapture-wayland`, `waycapture-kwin` | `clap`, `tracing-subscriber` |
<!-- crates:end -->

- **Depends on**: the workspace crates a crate may use. **Tests also use**: what its
  `[dev-dependencies]` may add. Anything else is an error.
- **Restricted dependencies** decide a display protocol, a GPU API, a command line, a file
  format or a backend; each may appear only in the crates that list it. Every other library
  is free to use by the rules of ARCHITECTURE.md §10. The restricted libraries:
  <!-- restricted:begin -->
  `ash`, `clap`, `dialoguer`, `dirs`, `drm`, `gbm`, `gl`, `image`, `jpegxl-rs`, `jxl-encoder`, `notify-rust`, `parley`, `pipewire`, `r-egl`, `r-egl-wayland`, `serde_json`, `smithay-client-toolkit`, `toml`, `tracing-subscriber`, `vello_cpu`, `wayland-backend`, `wayland-client`, `wayland-protocols`, `wayland-protocols-misc`, `wayland-protocols-plasma`, `wayland-protocols-wlr`, `zbus`
  <!-- restricted:end -->
- The table lists what is allowed, not what is used.
- [EXCEPTIONS.toml](EXCEPTIONS.toml) lists where the code doesn't follow these rules yet;
  the gate accepts exactly those entries and fails on any it no longer needs.

**Headless first**: everything runs without a desktop session in unit tests, through pure
domain logic and ports with hand-written fakes.

