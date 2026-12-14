# Groot Engine Examples

This directory contains complete, runnable examples demonstrating the 2D and 3D capabilities of the Groot game engine in Ube.

All examples compile to **WASI 0.2 WebAssembly Components** and run on the native host (`winit` + `wgpu` + `wasmtime`).

---

## Prerequisites

1. **Rust toolchain & Cargo**: Ensure `cargo` and `rustc` are available on your system.
2. **Project Ube Compiler**: Use the compiler binary located at `bin/ube` relative to the repository root (or `../bin/ube` from inside `_groot`).
   > **Note:** If you have an older global `ube` installed (e.g. in `/usr/local/bin/ube`), it may lack recent WASI 0.2 component bindings (such as `ube:graphics/gpu3d@0.2.0`). Always invoke `../bin/ube` from `_groot/`.

---

## Quick Run Helper (`./run.sh`)

A helper script [`./run.sh`](run.sh) is provided in `_groot` to build and run any example with a single short command without dealing with multiline paste errors or path flags:

```bash
cd _groot

# Run the 2D platformer (default if no argument provided)
./run.sh 002_platformer

# Or run any other example by folder name:
./run.sh 001_bunnymark
./run.sh 003_physics_sandbox
./run.sh 004_generational_ecs
./run.sh 005_camera_and_coords
./run.sh 006_cubes_3d
./run.sh 007_host_tick_3d
./run.sh 008_solar_system_3d
./run.sh 009_frustum_culling_3d
./run.sh 010_procedural_mesh_3d
./run.sh 011_particle_fountain_3d
./run.sh 013_persistent_state
./run.sh 014_bot_buddy_third_person
./run.sh flappy_groot
```

| Directory | Name | Type | Description |
| :--- | :--- | :--- | :--- |
| [`001_bunnymark/`](001_bunnymark/README.md) | **Bunnymark Benchmark** | 2D | 1,000 bouncing sprites stress-testing batch vertex submission and regional bump arenas. |
| [`002_platformer/`](002_platformer/README.md) | **2D Platformer** | 2D | Kinematics, gravity, jump curves, input management, and AABB collision manifolds. |
| [`003_physics_sandbox/`](003_physics_sandbox/README.md) | **Physics Sandbox** | 2D | Dynamic particle and box collisions, impulse and momentum resolution. |
| [`004_generational_ecs/`](004_generational_ecs/README.md) | **Generational ECS** | 2D | Safe entity handles, slot reuse, and stale lookup safety without garbage collection. |
| [`005_camera_and_coords/`](005_camera_and_coords/README.md) | **Camera & Coordinates** | 2D | Orthographic 2D camera, world-to-screen transforms, pan, and zoom. |
| [`006_cubes_3d/`](006_cubes_3d/README.md) | **3D Instanced Cubes** | 3D | Orbiting 3D camera, directional lighting, mesh primitives, and instanced draw calls. |
| [`007_host_tick_3d/`](007_host_tick_3d/README.md) | **Host-Driven Tick (3D)** | 3D | Inverted game loop: guest exports `init()` and `tick(dt: f32) -> bool` driven by host events. |
| [`008_solar_system_3d/`](008_solar_system_3d/README.md) | **3D Solar System** | 3D | Hierarchical parent→child transforms, tinted instancing, and quaternion orbital mechanics. |
| [`009_frustum_culling_3d/`](009_frustum_culling_3d/README.md) | **Frustum Culling (3D)** | 3D | Extracts `math::Frustum` planes and culls 400 pillars against `math::AABB3D` bounds before submitting instances. |
| [`010_procedural_mesh_3d/`](010_procedural_mesh_3d/README.md) | **Procedural Mesh (3D)** | 3D | Builds a custom octahedron vertex/index buffer in Ube, uploads it, and tumbles it with quaternions. |
| [`011_particle_fountain_3d/`](011_particle_fountain_3d/README.md) | **Particle Fountain (3D)** | 3D | 300 gravity-driven particles with ground bounces, lifecycle recycling, and `color::lerp` gradients. |
| [`013_persistent_state/`](013_persistent_state/README.md) | **Persistent Session State** | 2D | Keeps score and session-best values alive between frames while rendering scratch data inside a regional arena. |
| [`014_bot_buddy_third_person/`](014_bot_buddy_third_person/README.md) | **Bot Buddy Third-Person (3D)** | 3D | Loads an animated Macaron GLB, blends Idle/Walk/Run/Jump clips, camera-relative movement, orbit camera, platform collision, and a bone-socketed prop. |
| [`flappy_groot/`](flappy_groot/README.md) | **Flappy Groot** | 2D | Full Flappy Bird game loop with entity recycling, flap physics, and regional scratch rendering. |
| [`camera/`](camera/README.md) | **3D Camera Systems Suite** | 3D | Five standalone camera controllers: first-person, third-person orbit, isometric tactical, cinematic shake, and spring-lag with dynamic FOV. |
| [`lighting/`](lighting/README.md) | **Lighting Laboratory** | 2D/3D | Day/night cycles, studio rigs, 2D torch attenuation, point-light grids, and rim/Fresnel lighting. |

---

## How to Build and Run

Run these commands from the `_groot` directory:

### 1. 01 Bunnymark
```bash
../bin/ube build examples/001_bunnymark/main.ube --target=wasi2 -o bunnymark.wasm
cargo run --manifest-path host/Cargo.toml -- bunnymark.wasm
```

### 2. 02 Platformer
```bash
../bin/ube build examples/002_platformer/main.ube --target=wasi2 -o platformer.wasm
cargo run --manifest-path host/Cargo.toml -- platformer.wasm
```

### 3. 03 Physics Sandbox
```bash
../bin/ube build examples/003_physics_sandbox/main.ube --target=wasi2 -o physics.wasm
cargo run --manifest-path host/Cargo.toml -- physics.wasm
```

### 4. 04 Generational ECS
```bash
../bin/ube build examples/004_generational_ecs/main.ube --target=wasi2 -o ecs.wasm
cargo run --manifest-path host/Cargo.toml -- ecs.wasm
```

### 5. 05 Camera & Coordinates
```bash
../bin/ube build examples/005_camera_and_coords/main.ube --target=wasi2 -o camera.wasm
cargo run --manifest-path host/Cargo.toml -- camera.wasm
```

### 6. 06 3D Instanced Cubes
```bash
../bin/ube build examples/006_cubes_3d/main.ube --target=wasi2 -o cubes3d.wasm
cargo run --manifest-path host/Cargo.toml -- cubes3d.wasm
```

### 7. 07 Host-Driven Tick (3D)
```bash
../bin/ube build examples/007_host_tick_3d/main.ube --target=wasi2 -o host_tick3d.wasm
cargo run --manifest-path host/Cargo.toml -- host_tick3d.wasm
```

### 8. 08 Solar System (3D)
```bash
../bin/ube build examples/008_solar_system_3d/main.ube --target=wasi2 -o solar3d.wasm
cargo run --manifest-path host/Cargo.toml -- solar3d.wasm
```

### 9. 09 Frustum Culling (3D)
```bash
../bin/ube build examples/009_frustum_culling_3d/main.ube --target=wasi2 -o culling3d.wasm
cargo run --manifest-path host/Cargo.toml -- culling3d.wasm
```

### 10. 10 Procedural Mesh (3D)
```bash
../bin/ube build examples/010_procedural_mesh_3d/main.ube --target=wasi2 -o procmesh3d.wasm
cargo run --manifest-path host/Cargo.toml -- procmesh3d.wasm
```

### 11. 11 Particle Fountain (3D)
```bash
../bin/ube build examples/011_particle_fountain_3d/main.ube --target=wasi2 -o particles3d.wasm
cargo run --manifest-path host/Cargo.toml -- particles3d.wasm
```

### 12. Flappy Groot
```bash
../bin/ube build examples/flappy_groot/main.ube --target=wasi2 -o flappy.wasm
cargo run --manifest-path host/Cargo.toml -- flappy.wasm
```

### 13. Camera Systems Suite

The camera suite is nested under `examples/camera/` and each sub-project carries its
own `ube.mod`, so build from inside the chosen example:

```bash
cd examples/camera/01_first_person
../../../../bin/ube build main.ube --target=wasi2 -o fps.wasm
cargo run --manifest-path ../../../../host/Cargo.toml -- fps.wasm
```

Or use the runner helper with a nested path:

```bash
./run.sh camera/01_first_person
./run.sh camera/02_third_person
./run.sh camera/03_top_down_isometric
./run.sh camera/04_cinematic_orbit
./run.sh camera/05_smooth_spring
```

See [`camera/README.md`](camera/README.md) for the math and controls of each controller.

### 14. Bot Buddy Third-Person (3D)

Loads the animated Bot Buddy GLB from `assets/` and runs a third-person
controller with Idle/Walk/Run/Jump state selection, orbit camera, platform
collision, and a hand-socketed energy cube.

```bash
./run.sh 014_bot_buddy_third_person
```

The helper sets `GROOT_ASSET_DIR` so `assets/bot_buddy.glb` resolves. To build
manually, see
[`014_bot_buddy_third_person/README.md`](014_bot_buddy_third_person/README.md).

---

## One-Line Verification Script

To build and verify compilation for all examples at once:

```bash
cd _groot
find examples -name main.ube | sort | while read -r entry; do
  echo "Compiling $entry..."
  ../bin/ube build "$entry" --target=wasi2 -o /dev/null
done
```
