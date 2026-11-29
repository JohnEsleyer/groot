# Camera 03 — Top-Down / Isometric Tactical Camera

## Core Concept
Implements an isometric strategy camera (ARPG / RTS style) with map panning, stepped $45^\circ$ view rotation, zoom scaling, and a ground focal reticle.

### Key Principles
1. **Narrow Tactical FOV**:
   - Uses a narrow FOV of $35^\circ$ ($0.61\,\text{rad}$) combined with a $55^\circ$ elevation angle to closely approximate true axonometric isometric projection while retaining depth cues.
2. **Ground-Plane Focal Anchor**:
   - The camera orbits around an arbitrary ground-space $(X, 0, Z)$ target point instead of a player character entity.
3. **Screen-Relative Tactical Panning**:
   - Panning inputs are projected along the camera's current isometric ground orientation, making controls intuitive regardless of the active rotation angle.
4. **Visual Focal Reticle**:
   - Renders a flattened marker cube directly on the terrain at `smooth_focal`, clarifying the exact center of rotation and interaction.
5. **Outpost Scene**:
   - A central citadel keep, perimeter walls, corner watchtowers, and an autonomous green patrol unit provide scale and motion cues.

---

## Controls

| Input | Action |
| :--- | :--- |
| `W` / `A` / `S` / `D` or Arrows | Pan Camera across world map |
| `Q` / `E` | Rotate Isometric Angle in $45^\circ$ steps |
| `R` / `F` | Zoom Camera In / Out |
| `Space` | Snap Camera back to central keep |
| `Escape` | Exit |

---

## How to Run

```bash
cd examples/camera/03_top_down_isometric
../../../../bin/ube build main.ube --target=wasi2 -o iso.wasm
cargo run --manifest-path ../../../../host/Cargo.toml -- iso.wasm
```

Or from `_groot`:

```bash
./run.sh camera/03_top_down_isometric
```
