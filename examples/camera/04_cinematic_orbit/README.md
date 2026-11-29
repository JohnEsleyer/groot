# Camera 04 — Cinematic Orbit & Trauma Camera Shake

## Core Concept
Demonstrates scripted cinematic cutscene cameras: smooth transitions between multiple focal targets, velocity-anticipating lookahead, and trauma-decay camera shake.

### Key Principles
1. **Multi-Target Focal Interpolation**:
   - Switches between 3 distinct framing targets:
     - Target 1: Central kinetic twisting sculpture.
     - Target 2: High-speed agile flying probe.
     - Target 3: Panoramic amphitheater crane shot.
   - Both camera eye position and look target interpolate independently, creating sweeping crane and dolly movements.
2. **Velocity Lookahead**:
   - When tracking the agile probe, the camera focal point leads ahead of the probe's current trajectory:
     $$\text{Target} = \vec{P} + \vec{V} \cdot \Delta t_{\text{lead}}$$
3. **Quadratic Trauma Camera Shake**:
   - Trauma variable $\tau \in [0, 1]$ decays linearly over time.
   - Shake displacement scales quadratically ($\tau^2$) across multiple asynchronous high-frequency trigonometric generators, ensuring natural, non-repeating impact jitter:
     $$\text{Offset} = (\sin(47t),\; \cos(53t),\; \sin(61t)) \times \tau^2$$
4. **Layered Noise Frequencies**:
   - X, Y, and Z use different frequencies ($47$, $53$, $61$) so the shake path never collapses into a single straight-line oscillation.

---

## Controls

| Input | Action |
| :--- | :--- |
| `1` | Focus on Central Kinetic Sculpture |
| `2` | Focus on Flying Agile Probe (with velocity lookahead) |
| `3` | Wide Panoramic Crane Shot |
| `Space` or `K` | Trigger Impact Camera Shake |
| `Escape` | Exit |

---

## How to Run

```bash
cd examples/camera/04_cinematic_orbit
../../../../bin/ube build main.ube --target=wasi2 -o cine.wasm
cargo run --manifest-path ../../../../host/Cargo.toml -- cine.wasm
```

Or from `_groot`:

```bash
./run.sh camera/04_cinematic_orbit
```
