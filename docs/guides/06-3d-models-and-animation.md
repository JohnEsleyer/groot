# 3D Models, PBR Materials & Animation

Groot can load Macaron-exported `.glb` files at runtime, draw static or skinned
meshes with PBR-style shading, and hot-reload assets while the game runs. The
guest API lives in `pkgs/groot/platform3d` (with `math::Mat4` / `math::AABB3D`
helpers), while parsing, skinning, and texture upload happen in the Rust host.

## Two asset workflows

### Workflow A — load a `.glb` from disk

Export a Macaron scene and copy the `.glb` into the host's asset directory:

```bash
macaron build path/to/scene --glb -o assets/hero.glb
```

By default the host looks in `./assets`; override it with `GROOT_ASSET_DIR`.
Paths passed to `load_model()` are relative to that root and may not escape it.

```ube
let hero = platform3d::load_model("hero.glb")
if !hero.is_valid() {
    // id 0 means the file was missing or failed to parse
}
```

### Workflow B — compile geometry into the component

`macaron build --ube` emits a self-contained Ube module that uploads meshes
through `platform3d::upload_mesh`, so no asset file is needed at runtime:

```bash
macaron build path/to/scene --ube -o src/generated/hero.ube
```

The generated module exposes `load_all()`, per-object `load_*()` functions, and
`scene_bounds()`. Bake world transforms into the exported vertices by composing
the scene before export; Workflow A keeps node transforms and animations.

## Drawing a model

Always set the camera and a light before drawing:

```ube
arena {
    platform3d::set_camera(cam.view_projection(), cam.position)
    platform3d::set_directional_light(
        math::vec3(0.3, -1.0, 0.5).normalized(),
        color::white(),
        1.0
    )

    // Optional: bind a texture and PBR parameters for following 3D draws.
    // texture_id 0 selects an untextured white material.
    platform3d::set_material(0, 0.55, 0.0, false)

    let root = math::mat4_from_trs(
        math::vec3(0.0, 0.0, 0.0),
        math::quat_from_euler_deg(0.0, angle_deg, 0.0),
        math::vec3(1.0, 1.0, 1.0)
    )

    hero.draw_instances([]math::Mat4{ move root })
}
```

`draw_instances` takes one or more `Mat4` transforms; each instance adds a white
tint automatically.

### Animation

```ube
// Evaluate clip "Open" at t seconds and draw at the given root transform.
hero.draw_animated("Open", t, root)

// Evaluate a bone / node / socket matrix at the same clip time.
let lid = hero.node_matrix("Lid", "Open", t)
let lid_x = lid.at(12)
```

Clip names come from the glTF animation names Macaron writes. If a clip is not
found the host draws the base pose. `node_matrix` returns the node's model-space
matrix (16 floats); it is useful for attaching props or spawning particles at
sockets.

### Bounds

```ube
let b = hero.bounds()
let center = math::vec3(
    (b.min.x + b.max.x) * 0.5,
    (b.min.y + b.max.y) * 0.5,
    (b.min.z + b.max.z) * 0.5
)
```

Bounds are in model space and include every mesh in the `.glb`.

## PBR material controls

`platform3d::set_material(texture_id, roughness, metallic, double_sided)`
applies to every subsequent `draw_instances` / `draw_model_*` call until changed:

| Parameter | Meaning |
| :--- | :--- |
| `texture_id` | Albedo texture from `gpu.upload-texture`; `0` = untextured white |
| `roughness` | `0.04` (glossy) to `1.0` (matte) |
| `metallic` | `0.0` (dielectric) to `1.0` (metal); tints the specular color |
| `double_sided` | Disable back-face culling and flip normals on back faces |

Textures are uploaded through the 2D `platform` bridge (or a direct extern),
then passed as `texture_id`.

## Hot reload

The host records each loaded `.glb` file's modification time. Poll once per
frame; when a file changes it is re-parsed, re-uploaded, and the model keeps its
id:

```ube
if platform3d::poll_hot_reload() {
    // optional: react to new clips / geometry
}
```

Pair this with `macaron watch scene.mac --glb -o assets/hero.glb` for a live
edit → export → hot-reload loop.

## Coordinate & matrix conventions

Macaron and Groot share the same conventions:

- Right-handed, **Y-up**, counter-clockwise winding.
- Column-major `Mat4`.
- Transform order is **Scale → Rotate → Translate** (`mat4_from_trs`).

Do not flip axes when copying transforms between the two projects.

## Host ABI

The WIT contract is in `wit/groot.wit`:

- `ube:graphics/gpu` — 2D vertices, texture upload/bind, frame present.
- `ube:graphics/gpu3d` — mesh upload, camera, light, material, instances.
- `ube:graphics/assets3d` — GLB load/unload, bounds, node matrices, animation,
  and hot reload.

Guests call these through the extern declarations in
`pkgs/groot/platform3d/platform3d.ube`; the Rust host implements them in
`host/src/gpu.rs` and `host/src/assets3d.rs`.
