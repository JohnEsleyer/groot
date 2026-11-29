# Camera 02 — Third-Person Orbit & Follow Camera

## Core Concept
Implements an over-the-shoulder chase camera mounted on an elastic spherical boom arm. The camera focuses on an avatar that moves relative to the camera's orientation.

### Key Principles
1. **Spherical Boom Arm Coordinates**:
   - The camera offset is calculated as:
     $$\vec{O} = (\sin\psi \cdot \cos\theta \cdot D, \; \sin\theta \cdot D, \; \cos\psi \cdot \cos\theta \cdot D)$$
   - Pitch is constrained to positive elevation angles ($[0.10, 1.35]\,\text{rad}$) so the boom never dives below the ground.
2. **Camera-Relative Control Scheme**:
   - Pressing `W` moves the character away from the camera, regardless of orbital orientation, by projecting input onto the camera's ground-plane forward/right vectors.
3. **Smooth Exponential Lag Follow**:
   - Instead of instantly snapping, the camera's world position interpolates towards the boom's ideal anchor:
     $$\vec{P}_{t+1} = \text{lerp}(\vec{P}_t, \; \vec{P}_{\text{desired}}, \; 9.0 \cdot \Delta t)$$
   - This delivers a weighted, cinematic trailing effect when sprinting or changing direction.
4. **Avatar Model**:
   - A cyan torso with a gold forward visor makes the character's facing direction visible against the scattered arena pillars.

---

## Controls

| Input | Action |
| :--- | :--- |
| `W` / `A` / `S` / `D` | Move Character relative to current camera heading |
| `Left` / `Right Arrow` | Orbit Camera Yaw around Character |
| `Up` / `Down Arrow` | Adjust Camera Boom Elevation (Pitch) |
| `Q` / `E` | Zoom Camera In / Out |
| `Escape` | Exit |

---

## How to Run

```bash
cd examples/camera/02_third_person
../../../../bin/ube build main.ube --target=wasi2 -o tps.wasm
cargo run --manifest-path ../../../../host/Cargo.toml -- tps.wasm
```

Or from `_groot`:

```bash
./run.sh camera/02_third_person
```
