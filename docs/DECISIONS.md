# Decisions

Why wayshot is the way it is. One entry per decision: dependencies above all
(ARCHITECTURE.md §10.2), but also layouts, formats and trade-offs a newcomer would
question. Newest last. When a decision is reversed, add a new entry and point the old one
to it; don't delete history.

Format:

```markdown
## <YYYY-MM-DD> <short title>

**Decision**: <what>. **Why**: <the reason, the constraint>. **Alternatives**: <what else
was considered, and why not>. **Cost**: <weight, binary size, lock-in>, if any.
```

---

## 2026-12-08 Remove `waymirror-egl` and `waymirror` example

**Decision** (the user, through the QA selector): remove the unpublished `waymirror-egl`
demo crate and the `libwayshot` `waymirror` example completely; keep `libwayshot`'s
`dmabuf`, `egl` and `screencast` library features. **Why**: `waymirror-egl` was a demo
binary that pulled in `gl_loader` (requiring a `CECILL-2.1` license exception) and
`wayland-egl`. **Alternatives**: keeping and refactoring `waymirror-egl`. **Cost**: none
for `libwayshot` or `wayshot` users.

## 2026-12-08 Drop Nix flake, packaging, and CI workflow

**Decision** (the user): remove `flake.nix`, `flake.lock`, `nix/` (`package.nix`,
`shell.nix`, `module.nix`, `INSTALL.md`), and `.github/workflows/nix.yml`. **Why**: avoids
maintaining Nix packaging, modules, and CI checks in-repo alongside upstream nixpkgs.
**Alternatives**: keeping `nix/` and `nix.yml` in-repo. **Cost**: Nix users build from
nixpkgs or Cargo directly.

## 2026-12-12 Next 2 (split to the spec): what the user settled

**Decision** (the user, QA selector, crates/README.md Next 2):
- Next 2 ends with three `EXCEPTIONS.toml` entries left, each naming the step that removes
  it: `waycapture-kwin` missing (Next 5), `gl` and `r-egl-wayland` in the EGL code (Next 4)
  and `waycast-vulkan` missing (added only if needed).
- `waypicker [-f plain|hex|hexalpha|rgb|rgba|hsl] [X,Y]`: the old `wayshot --color`
  formats; the point comes from the argument, or from stdin without one
  (`waysip -p | waypicker`).
- `waycast-pipewire` passes dmabufs through untouched and, when the compositor offers only
  shm, publishes the shm frames as PipeWire memfd buffers, never converted.
- waypicker, wayfreeze and waycast get a README and `--help`; no man pages or completions.
- Every crate is version 0.1.0, wayshot and waysip included, although crates.io has
  wayshot 1.7.1 and waysip 0.7.0: publishing isn't planned for now.
- The family keeps the name `waycast` though crates.io's `waycast` is an unrelated crate.
- The deploy workflows are left as they are (the repository is split later), though
  `deploy_wayshot.yml` publishes only `wayshot`.
**Why**: the user's answers.
**Cost**: `cargo install wayshot` / `waysip` keep installing the published 1.7.1 / 0.7.0;
`deploy_wayshot.yml` can't release until it publishes `wayshot-core` and `wayshot-app`
first; waycast needs another crates.io name before it is ever published.

## 2026-12-13 waycast's command line

**Decision** (the user, QA selector, step E of Next 2): `waycast [-o OUTPUT] [--fps N] [-c]
[-G REGION] [--print-format] [--pipewire]`. Streaming writes only bare frames on stdout and
nothing else; `--print-format` prints `WIDTHxHEIGHT PIX_FMT FPS` on stdout (ffmpeg's pixel
format names, such as `1280x720 bgr0 60`) and exits. Frames come at a constant `--fps`,
the last one repeated while the screen doesn't change. A frame size change mid-stream is
an error. With `-G`, stdout gets the region's rows cropped on the CPU and PipeWire gets a
crop meta over the untouched buffer. **Why**: non-error output never goes to stderr; raw
frames carry no timestamps, so `ffmpeg -f rawvideo -framerate N` needs a constant rate;
ffmpeg is the main consumer of raw frames; `-G` is the spec's region parameter.
**Alternatives**: the format line once on stderr (non-error output on stderr); frames only
on damage (wrong playback speed); DRM fourcc names (mapped by hand); no region.
**Cost**: scripts run `waycast --print-format` before streaming; an idle screen still
costs a frame copy per tick.

## 2026-12-13 waycast's PipeWire sink and EGL backend

**Decision** (mine, within step E of Next 2):
- `waycast-pipewire` uses `pipewire` 0.10 (pipewire-rs, MIT, the maintained bindings) with
  `v0_3_34` for `pw_stream_trigger_process`. A thread of its own owns the main loop, the
  stream and the buffers' fds; the sink talks to it over channels, so no `Rc` crosses
  threads. The stream drives the graph and sends each frame from its process callback
  (queued before the trigger, a driver's buffer never reached the consumer). Its buffers
  are the capture session's own (`ALLOC_BUFFERS`); metas: a header (timestamp) and the
  crop.
- `waycast-egl` uses `r-egl` directly (its `static` feature), not `r-egl-wayland`: the
  display is on the GPU (`EGL_EXT_platform_device`, else Mesa's surfaceless platform), so
  no Wayland display is needed. Its EXCEPTIONS entry is `gl` alone (Next 4), not `gl` and
  `r-egl-wayland`. With several GPUs it takes the first device; matching the compositor's
  render node is Next 4's.
- The waycast crates use `rustix` (unrestricted) for polling the Wayland fd, memfds and
  timestamps.
**Why**: no PipeWire object is `Send`; a stream whose buffers are the session's is
what passes dmabufs through untouched; the read-back needs no window system.
**Alternatives**: `pw_thread_loop` (unsafe in pipewire-rs 0.10, shares `Rc`s across
threads); copying frames into PipeWire's own buffers (a copy per frame); keeping
`r-egl-wayland` (a Wayland display only to reach the GPU).
**Cost**: one thread per stream; frames wait for the next graph cycle.

## 2026-12-13 waycast streams 30 frames a second by default

**Decision** (mine, within step E of Next 2): `--fps` defaults to 30. **Why**: raw frames
of a 1920x1080 output at 60 a second are about 500 MB/s through a pipe; 30 is the common
screen-recording rate. **Alternatives**: 60 (smoother, twice the bandwidth). **Cost**: a
user who wants 60 says so.

## 2026-12-13 At most two GPU-rendered sways run at once in live tests

**Decision** (the user's, QA selector): the test harness serializes GPU sways through
machine-wide lock files (`GPU_SLOTS` = 2), on top of the one-sway-per-two-CPUs slots.
**Why**: a stress run starting about 100 GPU sways at once crashed the NVIDIA GPU
(`NV_ERR_RESET_REQUIRED`, a reboot to recover). **Alternatives**: stress without GPU tests
(no flakiness check for them); no change (the crash can recur). **Cost**: GPU tests queue,
so stress runs take a few minutes longer.

## 2026-12-13 The rest of the plan: order, fonts, Vulkan, a JPEG XL benchmark, an audit

**Decision** (the user's, QA selector and their message): the `gbm` fork (now Next 5)
comes before KDE (now Next 6); a full audit (Next 7) ends the work before the split.
waysip gets a `font` config key (a family name or a path) that loads only that font;
without it the default font is found lazily. `waycast-vulkan` is built on `ash` from git
(Next 4), although EGL already reads back GPU frames. `jxl-encoder` and `jpegxl-rs` are
benchmarked; the numbers are recorded and the default encoder stays. **Why**: the user's
priorities. **Alternatives** asked: font config only / lazy loading only; leaving
`waycast-vulkan` missing; switching the JPEG XL default on the numbers. **Cost**: a git
dependency (`waycast-vulkan` can't be published until an `ash` release).

## 2026-12-13 Capturing all outputs at once: measured, not adopted

**Decision** (mine, Next 3): `capture_frames` keeps capturing one output after another.
**Why**: a version with one event queue per output (every session asked for its
constraints, then every frame captured, then all awaited) made no difference on a
private headless sway, 1920x1080 outputs, `screenshot_all` (`scripts/measure.py`):
1 output 78.3 → 78.2 ms (5 shots), 4 outputs pixman 121.1 → 120.4 ms, 4 outputs GPU
104.9 → 103.4 ms; per shot 24.8 → 24.4 ms. The time is the compositor copying pixels on
its one thread, which overlapping requests can't shorten. **Alternatives**: keep it for
compositors that hold a capture until the output's next vblank (not measurable here).
**Cost**: none; it can come back with numbers from such a compositor.

## 2026-12-13 waycast-egl loads its GL calls itself

**Decision** (mine, Next 4): `waycast-egl` drops the `gl` crate and loads the twelve
OpenGL ES 2 entry points its read-back makes through `eglGetProcAddress` into a table of
its own (the `gl` module), with the eight constants they take. **Why**: the plan's Next 4
("r-egl only"); the guide said one GL call, the read-back makes twelve (textures,
framebuffers, `glReadPixels`), all as small to declare as the one. A live test on a GPU
sway now reads a dmabuf back through EGL (there was none). **Alternatives**: keep `gl`
(a generated binding of all of GL for twelve calls). **Cost**: the signatures are ours
to keep right (checked by that test).

## 2026-12-13 waycast-vulkan: on ash master, imports dmabufs, copies to host memory

**Decision** (the user's to build it on `ash` from git; the rest mine, Next 4):
`waycast-vulkan` depends on `ash = { version = "0.38.0", git = ash-rs/ash, branch =
"master" }` (features `loaded`, `std`, `debug`; the version is the one master declares, so
cargo-deny doesn't take the git dependency for a wildcard; `deny.toml` allows the source).
`VulkanBackend` asks for Vulkan 1.2 and a device with `VK_KHR_external_memory_fd`,
`VK_EXT_external_memory_dma_buf`, `VK_EXT_image_drm_format_modifier` and
`VK_EXT_queue_family_foreign`; it imports a one-plane 8-bit RGB dmabuf as an image with its
explicit modifier, takes it from the foreign queue, copies the crop into host-visible
memory and swaps BGRA to RGBA on the CPU. `new()` takes the first such GPU;
`for_render_node(path)` the one behind a render node (`VK_EXT_physical_device_drm`), as
the buffers must be read on the GPU that made them (this machine has two). With both
`egl` and `vulkan` on, waycast uses EGL. A live test reads a GPU sway's dmabuf back through
each. **Why**: ash's last release (0.38, 2024) predates Vulkan 1.4 headers; the plan
builds Vulkan anyway, although EGL already reads back. **Alternatives**: a GPU blit to
RGBA (a second image and a render or blit pass, for a swap the CPU does in one loop);
multi-plane formats (none of waycast's capture formats has two planes). **Cost**: a git
dependency: neither `waycast-vulkan` nor anything depending on it publishes to crates.io
until an `ash` release.

## 2026-12-13 waycast on KDE: KWin's screencast node, passed on

**Decision** (the plan's pass-through; the rest mine, Next 6): with `kwin`, when binding
ext-image-copy-capture fails and `--pipewire` is given, waycast binds
`zkde_screencast_unstable_v1` (versions 1 to 4; `wayland-protocols-plasma` 0.3.12, client
only), asks for `stream_output` (`-o`, else the first output) or, from version 3,
`stream_region` (`-G`, at the highest output scale), the pointer embedded with `-c`, else
hidden; prints the node KWin names and waits until KWin closes the stream. `--fps` is
unused (KWin paces its stream); raw frames and `--print-format` still need
ext-image-copy-capture. `data/waycast.desktop` has
`X-KDE-Wayland-Interfaces=zkde_screencast_unstable_v1`, KWin's grant for restricted Wayland
interfaces. **Verified**: on a headless KWin 6.8.4 with a private PipeWire daemon, the
node waycast prints for an output and for a region is one of the daemon's nodes. Not
verified: frames from it (the waycast-pipewire consumer test needs a format GStreamer
negotiates; see the GStreamer finding of Next 2).

## 2026-12-13 Correction: KWin's screencast frames weren't consumed

The entry above ("waycast on KDE") ends with "see the GStreamer finding of Next 2", which
this log doesn't hold. What is true: no frame was taken from KWin's node. A manual
`gst-launch-1.0 pipewiresrc path=NODE` got none within 10 seconds, as `pipewiresrc` isn't
linked without a session manager (waycast's own PipeWire test links ports with `pw-link`);
that test wasn't extended to KWin.

## 2026-12-13 KWin and sway live tests share one slot pool

**Decision** (mine): the KWin harness takes sway's `live-slot-N` lock files instead of
its own `kwin-slot-N`, both counting one slot per two CPUs. **Why**: with two pools, twice
as many compositors ran at once; `scripts/stress.sh 20` then failed 15 of 860 runs, all in
waycast's `shared_memory_frames_reach_a_pipewire_consumer` timing out waiting (10 s) for
GStreamer's port: tests that ran 1-2 s took 90-130 s. The slot pool is the harnesses'
load limit; it must count every compositor. Gates and stress were green before KWin tests
existed (20 x 37 binaries).

## 2026-12-13 The audit's open questions (docs/AUDIT.md §8)

**Decisions** (the user's, in a QA after the audit):

- **waycast uses the compositor's GPU.** The EGL and Vulkan backends will open the render
  node the compositor names (linux-dmabuf feedback), exposed from `WayshotConnection`,
  instead of the first GPU that imports dmabufs. **Why**: on a machine with two GPUs the
  first one can be the wrong one; the user preferred correctness over a `--gpu` override
  or a documented limitation.
- **`-G` is clipped to the bounding box of all outputs.** A region across monitors and
  the gaps between monitors stay as before; only the part outside every output (always
  transparent) is cut. **Why**: a hand-typed `-G '0,0 60000x60000'` allocated ~14 GB;
  grim clips the same way. Trade-off accepted: a region hanging off the desktop's edge
  comes out smaller than asked.
- **No cap on waycast's `--fps`.** **Why**: the user asks for it explicitly; high rates are
  legitimate for testing, and nothing breaks.
- **`--list-outputs` falls back to `list_outputs`.** Listing stays on the capture
  connection; only when ext-image-copy-capture is missing does wayshot list through
  `waycapture_wayland::list_outputs` (plain outputs). **Why**: the user wanted it as a
  fallback, not a second path for every compositor.
- **Next 8 (splitting the repository) waits** until these are done and the branch is
  reviewed and pushed.

## 2026-12-13 Its own repository

**Decisions** (the user's, in a QA): each family moved from the monorepo (wayshot's
`experimental/monorepo`, 598cf66) to its own repository under github.com/gigas002:
waycapture, waycast, wayfreeze and waypicker on `master`, wayshot and waysip on
`experimental/ng`. Each starts with one import commit; the history stays in the monorepo
branch, which is kept. The other families use waycapture as a git dependency on its
`master` branch, pinned by `Cargo.lock`, until it is on crates.io. Each repository has its
own copy of the tooling and agent docs, adapted to its crates; CHANGELOG, DECISIONS and
AUDIT were split by family (an entry naming no family went to every repository), and
older entries stay as they were written. The deploy workflows moved as they were
(wayshot's and waycapture's) and are not fixed yet.

**Decision** (mine): `scripts/check_crates.py` checks the use of crates the rules table
names but another repository holds (the waycapture crates) like a member's, so the
dependency rules still hold across repositories.

## 2026-12-13 waycast streams windows

**Decision** (the user's, for the xdg-desktop-portal-gigas ScreenCast portal): waycast
streams a window as well as an output, so the portal can offer windows. `--toplevel
IDENTIFIER` picks it by the compositor's identifier, as `wayshot --toplevel` does; a window
takes no region, and a resize ends the stream like an output's does.

**Decision** (mine): the capture session takes a `Source` (an output or a window) and binds
the matching capture-source manager; everything after the source (constraints, buffers,
frames, PipeWire) is shared. KWin's path has no windows: `--toplevel` there is bad usage.

## 2026-12-14 Review fixes: major-only versions, waycapture 0.2, changelog

**Decisions** (the user's, from their review and a QA): dependencies name only their major
version (`clap = "4"`); a `0.x` version keeps its minor. waycapture 0.2's API names no
consumer, and waycast follows (`CaptureConnection`, `Sway::capture`, one live-test switch
`WAYCAPTURE_LIVE_TESTS`). The changelog keeps only waycast's own releases from 0.1.0. A TODO in waycast-pipewire
tracks `pipewire-native`, a pure-Rust PipeWire client. **Why**:
the user's review. **Cost**: a minor release (0.2.0), as waycapture's API broke.

## 2026-12-21 Quick gate per commit, all gates before a push

**Decision**: every commit passes `scripts/gates.sh quick` (formatting, clippy and tests at
the default level); the full `scripts/gates.sh` runs once, before a push and before an
agent reports a job done (AGENTS.md rule 1, ARCHITECTURE.md §11). **Why**: the full run
builds clippy and the tests three times, too slow for small commits; the quick gate still
keeps each commit building and passing its tests, so commits can be cherry-picked and
bisected. **Alternatives**: the full gates on every commit (slow, and it pushes towards
bigger commits); only `cargo check` and fmt per commit (a commit with a failing test can
land). **Cost**: a failure at another feature level, in the docs or in `cargo deny` shows
up at the end of a job instead of at the commit that caused it.

## 2026-12-21 `cargo update` at the start of every job

**Decision**: every job starts with `cargo update`; a changed `Cargo.lock` passes the quick
gate and is committed on its own, `chore: bump deps`, before any other change (AGENTS.md
rule 7, WORKFLOW.md phase 0). **Why**: the work is built and tested against current
dependencies, and the bump can be cherry-picked or reverted apart from the work.
**Alternatives**: updating once before a push (the work was tested against stale
dependencies; a break shows up late); folding the lock into the first change (unrelated
churn in that commit). **Cost**: one more commit in most jobs.

## 2026-12-21 Manual upgrades weighed, never silent

**Decision**: after `cargo update`, agents check what it could not apply (new majors) and
new APIs of updated crates; each that would improve the project goes to the user in the QA
selector with its pros, cons and price, and is done only if picked (AGENTS.md rule 7,
WORKFLOW.md phase 0). **Why**: a major upgrade can remove code or speed things up, but it
can also break an interface or raise the MSRV; the user decides with the trade-off in
front of them. **Alternatives**: waiting for dependabot's weekly pull request (no
assessment of what the upgrade buys); upgrading majors without asking (surprise breakage).
**Cost**: one more question in jobs where an upgrade is worth it.

## 2026-12-21 Smallest commits, one changelog commit per job

**Decision**: each commit is the smallest change that stands on its own (builds, passes the
quick gate, carries its tests and the docs it makes true); CHANGELOG lines are written
together in one `docs: update changelog` commit before a push (AGENTS.md rule 2,
WORKFLOW.md § Commits). **Why**: small commits can be cherry-picked onto other branches and
reverted alone; a CHANGELOG line in each commit makes nearly every cherry-pick conflict on
`CHANGELOG.md`. **Alternatives**: the changelog line in each commit (complete commits, but
conflicting cherry-picks); tests, code and docs in separate commits (a fix could be picked
without its regression test, and a test-only commit fails on its own). **Cost**: a
cherry-picked change needs its changelog line picked or written by hand.

## 2026-12-21 The user picks the branch

**Decision**: agents always ask, in the QA selector, which branch a change goes into (a new
branch, the current one, or another), even when nothing else is open (AGENTS.md rule 9).
**Why**: where a change lands (a pull request, a release branch, straight onto the default
branch) is the user's decision, and a wrong guess means moving commits around.
**Alternatives**: always a new `feat/`/`fix/` branch (wrong when the user works on one
branch, or wants the change on an existing one). **Cost**: one question in every job.

## 2026-12-21 Skills in `.agents/skills`, linked for Claude Code

**Decision**: the skills live in `.agents/skills/`, which Codex and Antigravity read; the
symbolic link `.claude/skills` points there for Claude Code, which reads only
`.claude/skills/`. **Why**: one copy of each skill for every agent; the vendor-neutral path
is read by two of the three without help. **Alternatives**: a copy per agent (they drift
apart); `.claude/skills` as the real directory and `.agents/skills` as the link (the same,
with the link on the side of the agents that read the shared path). **Cost**: a Windows
clone without symbolic links enabled (`core.symlinks`) gets a text file instead of the
link, and Claude Code finds no skills there.

## 2026-12-21 One `AGENTS.md` for every coding agent

**Decision**: `AGENTS.md` holds the instructions for every agent, with a table of what
each one reads, where its skills are and which tool is its QA selector (Claude Code
`AskUserQuestion`, Codex `request_user_input`, Antigravity `ask_question`), and how to
ask without one. `CLAUDE.md` only imports it (`@AGENTS.md`), because Claude Code reads
`AGENTS.md` itself only when there is no `CLAUDE.md`. **Why**: Codex, Antigravity and most
other agents read `AGENTS.md`; one file means no two agents follow different rules
(AGENTS.md rule 12). Procedures stay in `docs/agents/` and the skills, so `AGENTS.md`
stays short, well under Codex's 32 KiB and Antigravity's 24 KB per-file limits.
**Alternatives**: a file per agent (`CLAUDE.md`, `GEMINI.md`, ...) with copied rules
(they drift apart); a symbolic link `CLAUDE.md` → `AGENTS.md` (no place for lines only
Claude Code needs, and Claude Code's editing tools refuse to write through it).

## 2026-12-22 Requirements name the major only

**Decision** (the user): dependency requirements in the `Cargo.toml` files name the major
only: `"1.2.3"` and `"1.2"` become `"1"`; before 1.0 the minor (`"0.32"`); `0.0.z`
requirements and those with an operator (`=`, `~`, ranges) are unchanged. **Why**: the
user's choice: an update within a major changes only `Cargo.lock`, which keeps the exact
versions; the manifests change for a new major. **Alternatives**: full `x.y.z`
requirements (every update edits the manifests). **Cost**: the manifests no longer state
the lowest version the code works with; a minimal-versions resolution could pick a release
without an API the code uses.

## 2026-12-24 PipeWire gets dmabufs and shared memory, the consumer picks

**Decision** (the user, QA selector): with GPU buffers, `--pipewire` also makes shared-memory
buffers and offers both formats, dmabufs first; frames are captured into the kind the
consumer settles on. This extends the 2026-12-12 rule (shm only when the compositor offers
no dmabufs). **Why**: the one format offered carried the GPU's tiled modifier as mandatory,
so a consumer that takes only linear or shared memory (isocast, a plain `pipewiresrc`)
failed with "no more input formats". **Alternatives**: a linear modifier when the compositor
lists it (consumers of shared memory still fail); a `--shm` flag (the caller has to know its
consumer, and loses zero-copy for all). **Cost**: four more memfds a stream, whose pages are
used only once captured into; when a later consumer takes the other kind, a frame already
asked for in the old kind is dropped, so on a still screen it waits for the next change.

## 2026-12-24 The PipeWire consumer picks the highest frame rate

**Decision** (the user, QA selector): the stream offers any `maxFramerate`, `--fps` as the
default, and sends at most the lower of `--fps` and what the consumer settles on
(`FrameSink::max_fps`). **Why**: it offered exactly `--fps`, so a consumer that asks for
exactly another rate (isocast: its project's 60 against the default 30) failed with "no more
input formats". **Alternatives**: accept any rate but keep sending at `--fps` (a slower
consumer gets more frames than it asked for); leave it to the caller's `--fps` (it can't know
the consumer's rate). **Cost**: a fractional rate is rounded down (23.976 to 23).
