# Groot Engine (Ube Edition)

**Groot** is a zero-GC, data-oriented **2D/3D game engine** written in **Ube**. Guest
games compile directly to **WASI 0.2 WebAssembly components** and run inside a native
Rust host built on **winit + wgpu + wasmtime**.

There is no garbage collector, no scripting VM, and no hidden per-frame heap growth:
persistent state lives in flat values and generational pools, while transient frame data
is allocated in regional bump arenas and reclaimed in one pointer reset.

The previous GoScript-based engine is preserved under `legacy/` for historical
reference.

---

## At a Glance

- **2D renderer** — color-vertex quad batching, `Camera2D`, world/screen transforms.
- **3D forward renderer** — indexed meshes, perspective camera, directional lighting,
  per-instance model matrices, optional per-instance tints, and PBR-style materials
  (albedo texture, roughness, metallic, double-sided).
- **Host-side GLB pipeline** — loads Macaron `.glb` files, evaluates animation clips
  with CPU skinning, exposes node/socket matrices, decodes textures, and hot-reloads
  assets when they change on disk.
- **Built-in primitives** — cube and ground plane meshes for quick 3D scenes.
- **Game systems** — generational ECS, AABB collision/raycasts, input state, texture
  atlas regions, timing/FPS tracking.
- **Two loop models** — guest-driven `main()` loops, or host-driven exported
  `init()` / `tick(dt)` entry points.
- **Single sandboxed ABI** — `ube:graphics@0.2.0` over the WASI 0.2 Component Model.

---

## Architecture

```text
┌───────────────────────────────────────────────────────────────┐
│                     GAME APPLICATION (Ube)                    │
│        gameplay, scenes, animation, UI, spawn logic           │
└──────────────────────────────┬────────────────────────────────┘
                               │
┌──────────────────────────────▼────────────────────────────────┐
│                     GROOT CORE (Ube)                          │
│  app · render · render3d · math · color · ecs · physics2d     │
│  input · assets · time · platform · platform3d                │
└──────────────────────────────┬────────────────────────────────┘
                               │ WASI 0.2 component imports
┌──────────────────────────────▼────────────────────────────────┐
│                  NATIVE HOST (Rust)                           │
│  winit window/events · wgpu 2D & 3D pipelines · wasmtime+WASI │
└───────────────────────────────────────────────────────────────┘
```

The guest owns simulation, batching, cameras, and draw-list construction. The host is a
thin, high-throughput hardware abstraction layer: it owns the window, swapchain, GPU
buffers/pipelines, input queue, and frame pacing.

### Execution models

1. **Guest-driven loop** — `main()` builds and presents frames synchronously through
   `ube:graphics/*` imports.
2. **Host-driven tick** — the component exports `init()` and `tick(dt: f32) -> bool`;
   `groot-host` calls them on each redraw, keeping timing and presentation on the host.

The runner auto-detects exported `tick`/`init` functions and falls back to the
synchronous `wasi:cli/run` path otherwise.

### Zero-GC frame memory

```ube
while game.is_running {
    arena {
        game.begin_frame()
        game.draw_rect(player.x, player.y, 32.0, 32.0, color::green())
        game.present()
    } // transient scratch memory wiped in one bump-pointer reset
}
```

---

## Quick Start

### Prerequisites

- **Rust / Cargo** — builds the native host.
- **Ube 2.0 compiler** — use the bundled `../bin/ube` from inside `_groot`, or a
  compatible `ube` on `PATH`.

### Build the Groot toolchain

From this `_groot` directory:

```bash
make tools
```

This builds `bin/groot`, `bin/groot-host`, and `bin/groot-monitor` (the ratatui live telemetry TUI).

To build and install the toolchain on your `PATH`:

```bash
./install.sh
```

### Run an example with `groot`

```bash
cd examples/01_bunnymark

# Build and run in debug mode (default, with live telemetry IPC)
groot start .

# Attach the 60 FPS ratatui TUI inspector in another terminal
groot monitor

# Or launch the game and monitor together
groot start . --monitor

# Build and run in optimized release mode (telemetry disabled)
groot start . --release
```

### Create a new project

```bash
groot init my_game
cd my_game
groot start .
```

Each project has a `groot.toml` manifest and imports engine packages directly via `groot/*` (e.g. `import "groot/app"`).

Type-check a guest without producing a binary:

```bash
ube check examples/02_platformer/main.ube
```

---

## Examples

All examples live under `examples/`, compile to WASI 0.2 components, and run on the
native host.

| Example | Type | What it demonstrates |
| :--- | :--- | :--- |
| [`01_bunnymark`](examples/01_bunnymark/README.md) | 2D | 1,000 bouncing entities stressing quad batching and frame arenas. |
| [`02_platformer`](examples/02_platformer/README.md) | 2D | Gravity, jump curves, input handling, and AABB collision response. |
| [`03_physics_sandbox`](examples/03_physics_sandbox/README.md) | 2D | Multi-body collisions, momentum, and impulse resolution. |
| [`04_generational_ecs`](examples/04_generational_ecs/README.md) | 2D | Generational handles, slot reuse, and stale-entity safety. |
| [`05_camera_and_coords`](examples/05_camera_and_coords/README.md) | 2D | Orthographic camera, pan/zoom, and world-to-screen conversion. |
| [`06_cubes_3d`](examples/06_cubes_3d/README.md) | 3D | 100 instanced cubes, orbiting camera, ground plane, directional light. |
| [`07_host_tick_3d`](examples/07_host_tick_3d/README.md) | 3D | Host-driven `init`/`tick` loop with a static instanced cube grid. |
| [`08_solar_system_3d`](examples/08_solar_system_3d/README.md) | 3D | Hierarchical parent→child transforms, tinted instancing, and quaternion orbits. |
| [`09_frustum_culling_3d`](examples/09_frustum_culling_3d/README.md) | 3D | Extracts frustum planes and culls 400 AABB pillars before instanced rendering. |
| [`10_procedural_mesh_3d`](examples/10_procedural_mesh_3d/README.md) | 3D | Generates a custom octahedron vertex/index buffer and tumbles it with quaternions. |
| [`11_particle_fountain_3d`](examples/11_particle_fountain_3d/README.md) | 3D | 300 gravity-driven particles with bounces, recycling, and color gradients. |
| [`14_bot_buddy_third_person`](examples/14_bot_buddy_third_person/README.md) | 3D | Animated Macaron GLB character with Idle/Walk/Run/Jump clips, camera-relative movement, orbit camera, platform collision, and a bone-socketed prop. |
| [`flappy_groot`](examples/flappy_groot/README.md) | 2D | Complete game loop with entity recycling, flap physics, and scratch rendering. |

See [`examples/README.md`](examples/README.md) for per-example build commands and a
one-line verification script.

### Loading Macaron models

Export a scene with `macaron build . --glb -o assets/hero.glb`, then load it at
runtime through `platform3d::Model3D`:

```ube
let hero = platform3d::load_model("hero.glb")
if hero.is_valid() {
    arena {
        platform3d::set_camera(cam.view_projection(), cam.position)
        platform3d::set_directional_light(math::vec3(0.3, -1.0, 0.5), color::white(), 1.0)
        hero.draw_animated("Idle", t, root)
        let socket = hero.node_matrix("Hand", "Idle", t)
    }
}
```

The host resolves paths against `GROOT_ASSET_DIR` (default `./assets`), decodes
textures, skins animated meshes, and re-imports the file when it changes. Poll
`platform3d::poll_hot_reload()` once per frame to pick up live edits. For a
zero-file workflow, `macaron build . --ube` emits a self-contained Ube module
that uploads triangulated meshes through `platform3d::upload_mesh`.

See [`docs/guides/06-3d-models-and-animation.md`](docs/guides/06-3d-models-and-animation.md)
for the full API, PBR material controls, and coordinate conventions.

---

## Engine Packages

| Package | Purpose |
| :--- | :--- |
| `pkgs/groot/app` | `EngineConfig`, `App` lifecycle, frame begin/present helpers. |
| `pkgs/groot/render` | `SpriteBatcher` (8-float vertices), `Camera2D`, quad/rect drawing. |
| `pkgs/groot/render3d` | `Camera3D` with view, projection, view-projection, and frustum. |
| `pkgs/groot/platform` | 2D guest bridge to `ube:graphics/window`, `gpu`, and `input`. |
| `pkgs/groot/platform3d` | 3D guest bridge: mesh upload, camera, light, PBR material, GLB models, animation, instanced draws, primitives. |
| `pkgs/groot/math` | `Vec2`, `Vec3`, `Mat4`, `Rect`, `Transform`, `Quat`, TRS/quaternion helpers, frustum/AABB types. |
| `pkgs/groot/color` | RGBA `Color`, presets, and interpolation. |
| `pkgs/groot/ecs` | Generational entity `World`, sprite/rigid-body components, handle lookup. |
| `pkgs/groot/physics2d` | AABB checks, collision manifolds, raycasts, MTV resolution. |
| `pkgs/groot/input` | Input state, per-frame edge detection, key code helpers. |
| `pkgs/groot/assets` | Texture-atlas regions and grid slicing. |
| `pkgs/groot/time` | Delta timing and FPS tracking. |

---

## Host ABI

The contract lives in [`wit/groot.wit`](wit/groot.wit) and is exposed to guests as
`ube:graphics@0.2.0`:

| Interface | Operations |
| :--- | :--- |
| `window` | `create-window` |
| `gpu` | `setup`, `set-vertices`, texture upload/bind, `draw-frame` |
| `gpu3d` | mesh upload/destroy, camera, directional light, PBR material, instanced draw, frame present |
| `assets3d` | GLB load/unload, bounds, node matrices, animated draws, hot reload |
| `input` | key/mouse down queries, mouse position |

The `groot-runner` world includes `wasi:cli/command@0.2.0`, so components can use WASI
clock, filesystem, stdio, and other standard interfaces alongside graphics.

**3D instance layout:** every instance is **20 floats** — 16 floats for a column-major
model matrix followed by 4 floats for an RGBA tint. Guest code should always emit this
canonical layout; `platform3d::draw_instances` and `draw_instances_tinted` handle packing
for you.

---

## Repository Layout

```text
_groot/
├── Cargo.toml                 # Rust workspace
├── run.sh                     # Build + run an example by name
├── wit/
│   └── groot.wit              # ube:graphics@0.2.0 / groot-runner world
├── host/                      # Native runner (winit + wgpu + wasmtime)
│   ├── Cargo.toml
│   └── src/
│       ├── main.rs            # component instantiation, loop detection, events
│       ├── window.rs          # winit window manager
│       ├── gpu.rs             # wgpu 2D batches and 3D forward/instanced pipelines
│       └── input.rs           # raw input queue and key/mouse state
├── pkgs/groot/                # Core Ube engine packages
│   ├── app/                   # App lifecycle and 2D frame harness
│   ├── render/                # SpriteBatcher and Camera2D
│   ├── render3d/              # Camera3D and frustum helpers
│   ├── platform/              # 2D guest→host bridge
│   ├── platform3d/            # 3D guest→host bridge and mesh primitives
│   ├── math/                  # 2D/3D math and matrices
│   ├── color/                 # RGBA color helpers
│   ├── ecs/                   # Generational entity world
│   ├── physics2d/             # AABB physics and raycasts
│   ├── input/                 # Input state and key codes
│   ├── assets/                # Texture atlas regions
│   └── time/                  # Frame timing and FPS
├── examples/                  # Runnable 2D and 3D examples with guides
├── docs/                      # Architecture docs and developer guides
├── _docs/                     # Engineering audits and post-mortems
├── llm.txt                    # Condensed API reference for LLM agents
└── legacy/                    # Previous GoScript engine (historical)
```

---

## Development

```bash
cd _groot

# Check the native host
cargo check --manifest-path host/Cargo.toml

# Build every example without keeping the artifacts
for ex in examples/*/main.ube; do
    ube build "$ex" --target=wasi2 -o /tmp/"$(basename "$(dirname "$ex")")".wasm
done
```

---

## Documentation

- [`docs/README.md`](docs/README.md) — documentation index and package quick reference.
- [`docs/architecture/01-system-overview.md`](docs/architecture/01-system-overview.md) —
  guest/host boundary and architecture rationale.
- [`docs/architecture/02-zero-gc-memory.md`](docs/architecture/02-zero-gc-memory.md) —
  arenas, pools, and affine ownership.
- [`docs/architecture/03-host-abi.md`](docs/architecture/03-host-abi.md) — the graphics
  ABI and batch submission.
- [`docs/guides/01-getting-started.md`](docs/guides/01-getting-started.md) — setup,
  compilation, and runner configuration.
- [`_docs/POST_MORTEM_3D_INSTANCING.md`](_docs/POST_MORTEM_3D_INSTANCING.md) — the 3D
  instance-stride and matrix-transpose incident.
- [`llm.txt`](llm.txt) — single-file API reference for LLM-assisted development.

---

## Macaron3D World Editor & Live Inspection

Groot's debug telemetry server supports a `world` snapshot command (`host/src/telemetry.rs`, `host/src/gpu.rs`) that streams the current frame's 3D camera, directional light, clear color, and `InstanceBatch` transforms/tints to `macaron-view --live /tmp/groot-telemetry-<pid>.sock`. `platform3d::Model3D.draw_instances_tinted` (`pkgs/groot/platform3d/platform3d.ube`) also supports per-instance tinting for `.glb` models exported from `.groot.json` worlds.
