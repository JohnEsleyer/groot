# Camera 01 — First-Person Perspective Controller

## Core Concept
Implements a first-person 3D camera controller (FPS / 6DOF free-look). The view direction is derived trigonometrically from independent `yaw` (horizontal heading) and `pitch` (vertical elevation) angles.

### Key Principles
1. **Spherical-to-Cartesian Look Vector**:
   - The forward look vector is derived as:
     $$\vec{F} = (\sin\psi \cdot \cos\theta, \; \sin\theta, \; -\cos\psi \cdot \cos\theta)$$
   - The target focus point is placed at `Eye + Forward`.
2. **Pitch Clamping**:
   - Vertical pitch is clamped between $-85^\circ$ ($-1.48\,\text{rad}$) and $+85^\circ$ ($+1.48\,\text{rad}$) to avoid gimbal singularity and inverted screen flips.
3. **Decoupled Ground Strafing**:
   - Movement vectors along the horizontal plane ($\vec{F}_{\text{horizontal}} = (\sin\psi, 0, -\cos\psi)$, $\vec{R}_{\text{horizontal}} = (\cos\psi, 0, \sin\psi)$) decouple travel speed from where the player is aiming their gaze.
4. **Orientation Landmarks**:
   - Four colored cardinal monuments (North Red Citadel, East Blue Obelisk, South Green Monolith, West Gold Archway) plus an inner colonnade make yaw and pitch changes immediately readable.

---

## Controls

| Input | Action |
| :--- | :--- |
| `W` / `S` | Move Forward / Backward along ground plane |
| `A` / `D` | Strafe Left / Right |
| `E` / `Space` | Ascend / Fly Up |
| `Q` | Descend / Crouch Down |
| `Left` / `Right Arrow` | Look Left / Right (Yaw) |
| `Up` / `Down Arrow` | Look Up / Down (Pitch) |
| `Escape` | Exit |

---

## How to Run

```bash
cd examples/camera/01_first_person
../../../../bin/ube build main.ube --target=wasi2 -o fps.wasm
cargo run --manifest-path ../../../../host/Cargo.toml -- fps.wasm
```

Or from `_groot`:

```bash
./run.sh camera/01_first_person
```
