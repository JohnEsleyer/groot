# Groot Engine — 3D Camera Systems & Mechanics Suite

This directory contains standalone examples showcasing different 3D camera projections, coordinate transformations, and follow algorithms in Groot using **Ube** and **WASI 0.2**.

---

## Suite Overview

| Example | Style | Key Mechanics Demonstrated |
| :--- | :--- | :--- |
| **[`01_first_person`](01_first_person/README.md)** | FPS / Free Fly | 3D look vectors from yaw & pitch, pitch clamping ($\pm 85^\circ$), decoupled ground strafing. |
| **[`02_third_person`](02_third_person/README.md)** | Chase / Over-the-Shoulder | Spherical orbit boom arm, camera-relative avatar steering, exponential position damping (`lerp`). |
| **[`03_top_down_isometric`](03_top_down_isometric/README.md)** | ARPG / RTS Tactical | Isometric projection elevation ($55^\circ$), map panning, focal reticle, distance zooming. |
| **[`04_cinematic_orbit`](04_cinematic_orbit/README.md)** | Cutscene / Showcase | Multi-target focal switching, velocity look-ahead tracking, procedural trauma camera shake. |
| **[`05_smooth_spring`](05_smooth_spring/README.md)** | Hover-craft / Vehicle | Critically damped spring follow, centrifugal heading lag, speed-adaptive dynamic FOV. |

Each project is self-contained with its own `main.ube`, `ube.mod`, `groot.toml`, and `README.md`.

---

## Core Mathematical Formulas

### 1. First-Person Forward Vector
Given yaw $\psi$ and pitch $\theta$:

$$\vec{F} = \begin{bmatrix} \sin\psi \cdot \cos\theta \\ \sin\theta \\ -\cos\psi \cdot \cos\theta \end{bmatrix}, \quad
\vec{R}_{\text{ground}} = \begin{bmatrix} \cos\psi \\ 0 \\ \sin\psi \end{bmatrix}$$

The horizontal forward vector is $\vec{F}_{\text{ground}} = (\sin\psi, 0, -\cos\psi)$.

### 2. Spherical Third-Person Orbit Offset
Given orbit yaw $\psi$, orbit pitch $\theta$, and boom distance $D$:

$$\vec{O} = \begin{bmatrix} \sin\psi \cdot \cos\theta \cdot D \\ \sin\theta \cdot D \\ \cos\psi \cdot \cos\theta \cdot D \end{bmatrix}, \quad
\text{Eye} = \text{Target} + \vec{O}$$

### 3. Smooth Damping (Exponential Lerp)
$$\vec{P}_{t+1} = \vec{P}_t + (\vec{P}_{\text{desired}} - \vec{P}_t) \cdot (1 - e^{-\lambda \cdot \Delta t}) \approx \text{lerp}(\vec{P}_t, \vec{P}_{\text{desired}}, \lambda \cdot \Delta t)$$

### 4. Dynamic Speed-Adaptive FOV
$$\text{FOV} = \text{FOV}_{\text{base}} + \left(\frac{\|\vec{V}\|}{\text{Speed}_{\text{max}}}\right) \cdot \Delta\text{FOV}$$

### 5. Trauma Camera Shake
$$\text{Offset} = \begin{bmatrix} \sin(47t) \\ \cos(53t) \\ \sin(61t) \end{bmatrix} \cdot \tau^2, \quad \tau \leftarrow \max(0, \tau - \lambda \Delta t)$$

---

## How to Run Any Example

All examples use the project-local `ube.mod`, so build from inside the example directory:

```bash
cd examples/camera/01_first_person
../../../../bin/ube build main.ube --target=wasi2 -o game.wasm
cargo run --manifest-path ../../../../host/Cargo.toml -- game.wasm
```

From the `_groot` directory you can also use the root runner helper, which supports
nested paths:

```bash
./run.sh camera/01_first_person
./run.sh camera/02_third_person
./run.sh camera/03_top_down_isometric
./run.sh camera/04_cinematic_orbit
./run.sh camera/05_smooth_spring
```

> **Note:** Build from the example directory (or with the project-local `ube.mod` as the
> active module). The examples import `github.com/JohnEsleyer/groot` and each
> `ube.mod` maps that module to `../../../pkgs/groot` with a `replace` directive.

---

## Shared Architecture

Every example follows the same frame structure:

1. `app::app_new(...)` + `game.start()` — create the window.
2. Load primitives with `platform3d::load_cube_mesh()` / `load_plane_mesh(size)`.
3. Read input with `game.input.is_key_down(...)` / `is_key_pressed(...)`.
4. Advance physics and camera state using `trace::dt()`.
5. Compute a `render3d::Camera3D`, then submit geometry inside an `arena { ... }` block.
6. `platform3d::present(r, g, b)` to swap buffers.

The render layer accumulates instance transforms and per-instance tints, then submits
everything through `platform3d::draw_instances_tinted(...)` to keep draw calls low.
