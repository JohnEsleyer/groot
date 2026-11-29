# Camera 05 — Elastic Spring Lag & Dynamic Speed-Adaptive FOV

## Core Concept
Implements a critically damped vehicle follow camera combined with speed-dependent dynamic Field-of-View (FOV) expansion, giving acrobatic flight and driving games a visceral sensation of velocity and momentum.

### Key Principles
1. **Centrifugal & Position Spring Lag**:
   - The camera boom does not attach rigidly to the vehicle; it acts as a damped physical spring.
   - During aggressive steering or acceleration, the camera swings out slightly wider than the vehicle's turn radius, simulating centrifugal inertia.
2. **Speed-Adaptive Dynamic FOV**:
   - At rest or low speeds, the camera maintains a standard cinematic $45^\circ$ FOV ($0.785\,\text{rad}$).
   - Pressing `Space` (Turbo Boost) accelerates the hovercraft to top speed and smoothly widens the FOV to $72^\circ$ ($1.257\,\text{rad}$):
     $$\text{FOV} = 45^\circ + \left(\frac{\text{speed}}{\text{top\_speed}}\right) \cdot 27^\circ$$
   - The resulting perspective compression and peripheral stretching creates an authentic hyperspeed tunnel vision sensation.
3. **Speed-Scaled Boom**:
   - Boom distance and height grow with forward speed, pulling the camera further back at velocity so the vehicle remains framed.
4. **Trailing Exhaust Particles**:
   - The speeder emits fading thrust particles into a fixed-capacity ring buffer, so the effect runs without per-frame slice shifting or allocation churn.
5. **Slalom Course**:
   - Alternating yellow gates along the X axis give the player a concrete path for testing steering, drag, and turbo FOV changes.

---

## Controls

| Input | Action |
| :--- | :--- |
| `W` | Accelerate / Forward Throttle |
| `S` | Brake / Reverse |
| `A` / `D` | Steer Speeder Left / Right |
| `Space` | Turbo Boost (widens FOV and unlocks top speed) |
| `Escape` | Exit |

---

## How to Run

```bash
cd examples/camera/05_smooth_spring
../../../../bin/ube build main.ube --target=wasi2 -o spring.wasm
cargo run --manifest-path ../../../../host/Cargo.toml -- spring.wasm
```

Or from `_groot`:

```bash
./run.sh camera/05_smooth_spring
```
