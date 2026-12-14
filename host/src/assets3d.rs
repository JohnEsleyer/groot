//! Host-owned 3D asset pipeline: GLB/glTF loading, PBR material extraction,
//! skeletal animation, CPU linear-blend skinning, socket queries and hot reload.
//!
//! Guests never see raw glTF: they get stable `model-id`s and ask the host to
//! draw them. This keeps the Wasm bump arena small and lets the asset format
//! evolve independently of the guest ABI.

use crate::gpu::GpuRenderer;
use std::collections::HashMap;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

const FLOATS_PER_VERTEX: usize = 8;

#[derive(Clone)]
struct Node {
    name: String,
    children: Vec<usize>,
    translation: [f32; 3],
    rotation: [f32; 4],
    scale: [f32; 3],
    mesh: Option<usize>,
}

#[derive(Clone)]
struct Skin {
    /// glTF node indices, in the same order as JOINTS_0 vertex values.
    joints: Vec<usize>,
    inverse_bind: Vec<[f32; 16]>,
}

struct SubMesh {
    mesh_id: u32,
    node: usize,
    texture: u32,
    base_color: [f32; 4],
    roughness: f32,
    metallic: f32,
    double_sided: bool,
    dynamic: bool,
    skin: Option<Skin>,
    /// Bind-pose vertices `[x,y,z,nx,ny,nz,u,v]` for CPU skinning.
    bind_vertices: Vec<f32>,
    joints: Vec<[u16; 4]>,
    weights: Vec<[f32; 4]>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AnimProp {
    Translation,
    Rotation,
    Scale,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Interp {
    Linear,
    Step,
    Cubic,
}

struct Channel {
    node: usize,
    prop: AnimProp,
    times: Vec<f32>,
    values: Vec<f32>,
    interp: Interp,
}

struct Clip {
    name: String,
    channels: Vec<Channel>,
}

struct Model {
    path: PathBuf,
    modified: Option<SystemTime>,
    nodes: Vec<Node>,
    roots: Vec<usize>,
    submeshes: Vec<SubMesh>,
    animations: Vec<Clip>,
    node_by_name: HashMap<String, usize>,
    bounds: [f32; 6],
    base_world: Vec<[f32; 16]>,
}

impl Model {
    fn destroy_meshes(&self, gpu: &mut GpuRenderer) {
        for sub in &self.submeshes {
            gpu.destroy_mesh(sub.mesh_id);
        }
    }
}

pub struct AssetManager {
    root: PathBuf,
    models: HashMap<u32, Model>,
    next_model_id: u32,
    #[cfg(target_os = "android")]
    android_app: Option<android_activity::AndroidApp>,
}

impl AssetManager {
    pub fn new() -> Self {
        let root = std::env::var_os("GROOT_ASSET_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                let assets = PathBuf::from("assets");
                if assets.is_dir() {
                    assets
                } else {
                    PathBuf::from(".")
                }
            });
        Self {
            root,
            models: HashMap::new(),
            next_model_id: 1,
            #[cfg(target_os = "android")]
            android_app: None,
        }
    }

    #[cfg(target_os = "android")]
    pub fn set_android_app(&mut self, app: android_activity::AndroidApp) {
        self.android_app = Some(app);
    }

    fn resolve(&self, path: &str) -> Option<PathBuf> {
        if path.is_empty() || path.contains('\0') {
            return None;
        }
        let candidate = Path::new(path);
        if candidate.is_absolute() {
            return None;
        }
        let mut rel = PathBuf::new();
        for component in candidate.components() {
            match component {
                Component::Normal(part) => rel.push(part),
                _ => return None,
            }
        }
        if rel.as_os_str().is_empty() {
            return None;
        }
        let full = self.root.join(rel);
        if full.is_file() {
            Some(full)
        } else {
            None
        }
    }

    pub fn load_glb(&mut self, path: &str, gpu: &mut GpuRenderer) -> u32 {
        #[cfg(target_os = "android")]
        if let Some(app) = &self.android_app {
            let clean = path.trim_start_matches("./");
            if let Ok(cstr) = std::ffi::CString::new(clean) {
                if let Some(mut asset) = app.asset_manager().open(&cstr) {
                    let mut bytes = Vec::new();
                    use std::io::Read;
                    if asset.read_to_end(&mut bytes).is_ok() {
                        return match build_model_from_slice(&bytes, gpu) {
                            Ok(model) => {
                                let id = self.next_model_id;
                                self.next_model_id = self.next_model_id.wrapping_add(1).max(1);
                                self.models.insert(id, model);
                                id
                            }
                            Err(err) => {
                                log::warn!("assets3d: failed to load {path} from APK assets: {err}");
                                0
                            }
                        };
                    }
                }
            }
        }

        let Some(full) = self.resolve(path) else {
            log::warn!("assets3d: refusing to load '{path}' outside asset root");
            return 0;
        };
        match build_model(&full, gpu) {
            Ok(model) => {
                let id = self.next_model_id;
                self.next_model_id = self.next_model_id.wrapping_add(1).max(1);
                self.models.insert(id, model);
                id
            }
            Err(err) => {
                log::warn!("assets3d: failed to load {}: {err}", full.display());
                0
            }
        }
    }

    pub fn unload(&mut self, id: u32, gpu: &mut GpuRenderer) {
        if let Some(model) = self.models.remove(&id) {
            model.destroy_meshes(gpu);
        }
    }

    pub fn get_bounds(&self, id: u32) -> Vec<f32> {
        self.models
            .get(&id)
            .map(|m| m.bounds.to_vec())
            .unwrap_or_default()
    }

    pub fn draw_instances(&self, id: u32, instance_data: &[f32], gpu: &mut GpuRenderer) {
        self.draw(id, None, 0.0, instance_data, gpu);
    }

    pub fn draw_animated(
        &self,
        id: u32,
        clip_name: &str,
        time_secs: f32,
        instance_data: &[f32],
        gpu: &mut GpuRenderer,
    ) {
        self.draw(id, Some(clip_name), time_secs, instance_data, gpu);
    }

    fn draw(
        &self,
        id: u32,
        clip_name: Option<&str>,
        time_secs: f32,
        instance_data: &[f32],
        gpu: &mut GpuRenderer,
    ) {
        let Some(model) = self.models.get(&id) else {
            return;
        };
        let is_animated = clip_name.is_some() && !model.animations.is_empty();
        let computed_world;
        let world: &[[f32; 16]] = if is_animated {
            let clip = clip_name.and_then(|name| {
                model
                    .animations
                    .iter()
                    .find(|clip| clip.name == name)
                    .or_else(|| model.animations.first())
            });
            computed_world = compute_world(model, clip, time_secs);
            &computed_world
        } else {
            &model.base_world
        };

        // Skin dynamic meshes once per draw (the pose is shared by all
        // instances; per-instance transforms are applied on the GPU).
        for sub in &model.submeshes {
            if !sub.dynamic {
                continue;
            }
            let Some(skin) = sub.skin.as_ref() else {
                continue;
            };
            let mut out = Vec::with_capacity(sub.bind_vertices.len());
            skin_into(sub, skin, &world, &mut out);
            gpu.update_mesh_vertices(sub.mesh_id, &out);
        }

        let (stride, count) = instance_stride(instance_data);
        if count == 0 {
            return;
        }

        // Pack all instances for each submesh into one contiguous buffer so
        // hardware instancing works for .glb models too.
        let mut packed = Vec::with_capacity(count * 20);
        for sub in &model.submeshes {
            packed.clear();
            for i in 0..count {
                let (instance, tint) = read_instance(instance_data, stride, i);
                let transform = if sub.dynamic {
                    instance
                } else {
                    mat4_mul(&instance, &world[sub.node])
                };
                let mut instance_tint = [
                    tint[0] * sub.base_color[0],
                    tint[1] * sub.base_color[1],
                    tint[2] * sub.base_color[2],
                    tint[3] * sub.base_color[3],
                ];
                // Fully transparent materials are almost always an authoring
                // oversight; keep them visible rather than invisible.
                if instance_tint[3] <= 0.0 {
                    instance_tint[3] = 1.0;
                }
                packed.extend_from_slice(&transform);
                packed.extend_from_slice(&instance_tint);
            }
            gpu.set_material_3d(sub.texture, sub.roughness, sub.metallic, sub.double_sided);
            gpu.draw_instances_3d(sub.mesh_id, &packed);
        }
    }

    pub fn node_matrix(&self, id: u32, node_name: &str, clip_name: &str, time_secs: f32) -> Vec<f32> {
        let Some(model) = self.models.get(&id) else {
            return identity().to_vec();
        };
        let Some(&node) = model.node_by_name.get(node_name) else {
            return identity().to_vec();
        };
        let clip = model.animations.iter().find(|clip| clip.name == clip_name);
        let world = compute_world(model, clip, time_secs);
        world.get(node).copied().unwrap_or_else(identity).to_vec()
    }

    /// Returns true when at least one loaded model was re-imported from disk.
    pub fn poll_hot_reload(&mut self, gpu: &mut GpuRenderer) -> bool {
        let ids: Vec<u32> = self.models.keys().copied().collect();
        let mut reloaded = false;
        for id in ids {
            let (path, old_modified) = match self.models.get(&id) {
                Some(model) => (model.path.clone(), model.modified),
                None => continue,
            };
            let new_modified = fs::metadata(&path).ok().and_then(|m| m.modified().ok());
            if new_modified.is_none() || new_modified == old_modified {
                continue;
            }
            match build_model(&path, gpu) {
                Ok(fresh) => {
                    if let Some(old) = self.models.insert(id, fresh) {
                        old.destroy_meshes(gpu);
                    }
                    log::info!("assets3d: hot-reloaded model {id} from {}", path.display());
                    reloaded = true;
                }
                Err(err) => {
                    log::warn!("assets3d: hot reload failed for {}: {err}", path.display());
                }
            }
        }
        reloaded
    }
}

fn instance_stride(data: &[f32]) -> (usize, usize) {
    if data.len() % 20 == 0 {
        (20, data.len() / 20)
    } else if data.len() % 16 == 0 {
        (16, data.len() / 16)
    } else {
        (20, 0)
    }
}

fn read_instance(data: &[f32], stride: usize, index: usize) -> ([f32; 16], [f32; 4]) {
    let mut m = [0.0f32; 16];
    let start = index * stride;
    m.copy_from_slice(&data[start..start + 16]);
    let mut tint = [1.0, 1.0, 1.0, 1.0];
    if stride >= 20 {
        tint.copy_from_slice(&data[start + 16..start + 20]);
    }
    (m, tint)
}

fn build_model(path: &Path, gpu: &mut GpuRenderer) -> Result<Model, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let mut model = build_model_from_slice(&bytes, gpu)?;
    model.modified = fs::metadata(path).ok().and_then(|m| m.modified().ok());
    model.path = path.to_path_buf();
    Ok(model)
}

fn build_model_from_slice(bytes: &[u8], gpu: &mut GpuRenderer) -> Result<Model, String> {
    let (doc, buffers, images) = gltf::import_slice(bytes).map_err(|e| e.to_string())?;
    let buffer_bytes: Vec<&[u8]> = buffers.iter().map(|b| b.0.as_slice()).collect();

    let mut nodes: Vec<Node> = Vec::with_capacity(doc.nodes().len());
    for node in doc.nodes() {
        let (translation, rotation, scale) = node.transform().decomposed();
        nodes.push(Node {
            name: node.name().unwrap_or("").to_string(),
            children: node.children().map(|c| c.index()).collect(),
            translation,
            rotation,
            scale,
            mesh: node.mesh().map(|m| m.index()),
        });
    }
    let mut node_by_name = HashMap::new();
    for (i, node) in nodes.iter().enumerate() {
        if !node.name.is_empty() {
            node_by_name.entry(node.name.clone()).or_insert(i);
        }
    }

    let roots: Vec<usize> = doc
        .default_scene()
        .or_else(|| doc.scenes().next())
        .map(|scene| scene.nodes().map(|n| n.index()).collect())
        .unwrap_or_default();

    let mut submeshes: Vec<SubMesh> = Vec::new();
    let mut texture_cache: HashMap<usize, u32> = HashMap::new();
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];

    for node in doc.nodes() {
        let Some(mesh) = node.mesh() else { continue };
        let node_index = node.index();
        let base_world = flatten_matrix(node.transform().matrix());
        let skin_data = node.skin().map(|skin| Skin {
            joints: skin.joints().map(|j| j.index()).collect(),
            inverse_bind: skin
                .inverse_bind_matrices()
                .map(|acc| read_f32_accessor(&acc, &buffer_bytes))
                .map(|flat| {
                    flat.chunks_exact(16)
                        .map(|c| {
                            let mut m = [0.0f32; 16];
                            m.copy_from_slice(c);
                            m
                        })
                        .collect()
                })
                .unwrap_or_default(),
        });

        for primitive in mesh.primitives() {
            if primitive.mode() != gltf::mesh::Mode::Triangles {
                continue;
            }
            let reader = primitive.reader(|b| Some(buffer_bytes[b.index()]));
            let positions: Vec<[f32; 3]> = reader
                .read_positions()
                .map(|it| it.collect())
                .unwrap_or_default();
            if positions.is_empty() {
                continue;
            }
            let vertex_count = positions.len();
            let normals: Vec<[f32; 3]> = reader
                .read_normals()
                .map(|it| it.collect())
                .unwrap_or_default();
            let uvs: Vec<[f32; 2]> = reader
                .read_tex_coords(0)
                .map(|tc| tc.into_f32().collect())
                .unwrap_or_default();
            let indices: Vec<u32> = reader
                .read_indices()
                .map(|i| i.into_u32().collect())
                .unwrap_or_else(|| (0..vertex_count as u32).collect());
            let joints: Vec<[u16; 4]> = reader
                .read_joints(0)
                .map(|j| j.into_u16().collect())
                .unwrap_or_default();
            let weights: Vec<[f32; 4]> = reader
                .read_weights(0)
                .map(|w| w.into_f32().collect())
                .unwrap_or_default();

            let material = primitive.material();
            let pbr = material.pbr_metallic_roughness();
            let base_color = pbr.base_color_factor();
            let roughness = pbr.roughness_factor();
            let metallic = pbr.metallic_factor();
            let double_sided = material.double_sided();
            let texture = pbr
                .base_color_texture()
                .map(|info| info.texture().source().index())
                .map(|idx| upload_image(gpu, idx, &images, &mut texture_cache))
                .unwrap_or(0);

            let mut vertices = Vec::with_capacity(vertex_count * FLOATS_PER_VERTEX);
            for i in 0..vertex_count {
                let p = positions[i];
                let n = normals.get(i).copied().unwrap_or([0.0, 1.0, 0.0]);
                let uv = uvs.get(i).copied().unwrap_or([0.0, 0.0]);
                vertices.extend_from_slice(&[p[0], p[1], p[2], n[0], n[1], n[2], uv[0], uv[1]]);

                let w = transform_point(&base_world, p);
                for k in 0..3 {
                    if w[k] < min[k] {
                        min[k] = w[k];
                    }
                    if w[k] > max[k] {
                        max[k] = w[k];
                    }
                }
            }

            let has_skin = skin_data.is_some()
                && joints.len() == vertex_count
                && weights.len() == vertex_count;
            let mesh_id = if has_skin {
                gpu.upload_mesh_dynamic(&vertices, &indices)
            } else {
                gpu.upload_mesh(&vertices, &indices)
            };
            if mesh_id == 0 {
                continue;
            }

            submeshes.push(SubMesh {
                mesh_id,
                node: node_index,
                texture,
                base_color,
                roughness,
                metallic,
                double_sided,
                dynamic: has_skin,
                skin: if has_skin { skin_data.clone() } else { None },
                bind_vertices: if has_skin { vertices } else { Vec::new() },
                joints: if has_skin { joints } else { Vec::new() },
                weights: if has_skin { weights } else { Vec::new() },
            });
        }
    }

    if min[0] == f32::INFINITY {
        min = [0.0; 3];
        max = [0.0; 3];
    }
    let bounds = [min[0], min[1], min[2], max[0], max[1], max[2]];

    let mut animations = Vec::new();
    for anim in doc.animations() {
        let mut channels = Vec::new();
        for channel in anim.channels() {
            let target = channel.target().node();
            let prop = match channel.target().property() {
                gltf::animation::Property::Translation => AnimProp::Translation,
                gltf::animation::Property::Rotation => AnimProp::Rotation,
                gltf::animation::Property::Scale => AnimProp::Scale,
                gltf::animation::Property::MorphTargetWeights => continue,
            };
            let sampler = channel.sampler();
            let times = read_f32_accessor(&sampler.input(), &buffer_bytes);
            let values = read_f32_accessor(&sampler.output(), &buffer_bytes);
            if times.is_empty() || values.is_empty() {
                continue;
            }
            let interp = match sampler.interpolation() {
                gltf::animation::Interpolation::Linear => Interp::Linear,
                gltf::animation::Interpolation::Step => Interp::Step,
                gltf::animation::Interpolation::CubicSpline => Interp::Cubic,
            };
            channels.push(Channel {
                node: target.index(),
                prop,
                times,
                values,
                interp,
            });
        }
        animations.push(Clip {
            name: anim.name().unwrap_or("").to_string(),
            channels,
        });
    }

    let default_locals: Vec<([f32; 3], [f32; 4], [f32; 3])> = nodes
        .iter()
        .map(|n| (n.translation, n.rotation, n.scale))
        .collect();
    let local_matrices: Vec<[f32; 16]> = default_locals
        .iter()
        .map(|(t, r, s)| trs_matrix(*t, *r, *s))
        .collect();
    let mut base_world = vec![identity(); nodes.len()];
    let mut visited = vec![false; nodes.len()];
    let root_parent = identity();
    let roots_copy = if roots.is_empty() {
        (0..nodes.len()).collect::<Vec<_>>()
    } else {
        roots.clone()
    };
    for &root in &roots_copy {
        if root < nodes.len() {
            walk_world(root, &root_parent, &nodes, &local_matrices, &mut base_world, &mut visited);
        }
    }
    for i in 0..nodes.len() {
        if !visited[i] {
            walk_world(i, &root_parent, &nodes, &local_matrices, &mut base_world, &mut visited);
        }
    }

    Ok(Model {
        path: PathBuf::new(),
        modified: None,
        nodes,
        roots,
        submeshes,
        animations,
        node_by_name,
        bounds,
        base_world,
    })
}

fn upload_image(
    gpu: &mut GpuRenderer,
    index: usize,
    images: &[gltf::image::Data],
    cache: &mut HashMap<usize, u32>,
) -> u32 {
    if let Some(&id) = cache.get(&index) {
        return id;
    }
    let Some(img) = images.get(index) else {
        return 0;
    };
    let rgba = image_to_rgba8(img);
    let id = gpu.upload_texture_rgba(img.width, img.height, &rgba);
    cache.insert(index, id);
    id
}

fn image_to_rgba8(img: &gltf::image::Data) -> Vec<u8> {
    use gltf::image::Format;
    let px = &img.pixels;
    match img.format {
        Format::R8 => px.iter().flat_map(|&r| [r, r, r, 255]).collect(),
        Format::R8G8 => px
            .chunks_exact(2)
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        Format::R8G8B8 => px
            .chunks_exact(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        Format::R8G8B8A8 => px.clone(),
        Format::R16 => px
            .chunks_exact(2)
            .flat_map(|p| {
                let v = p[0];
                [v, v, v, 255]
            })
            .collect(),
        Format::R16G16 => px
            .chunks_exact(4)
            .flat_map(|p| [p[0], p[0], p[0], 255])
            .collect(),
        Format::R16G16B16 => px
            .chunks_exact(6)
            .flat_map(|p| [p[0], p[2], p[4], 255])
            .collect(),
        Format::R16G16B16A16 => px
            .chunks_exact(8)
            .flat_map(|p| [p[0], p[2], p[4], p[6]])
            .collect(),
        Format::R32G32B32FLOAT | Format::R32G32B32A32FLOAT => {
            let comps = if matches!(img.format, Format::R32G32B32FLOAT) {
                3
            } else {
                4
            };
            let mut out = Vec::with_capacity((px.len() / 4 / comps) * 4);
            for chunk in px.chunks_exact(4 * comps) {
                let mut rgba = [255u8; 4];
                for c in 0..comps {
                    let f = f32::from_le_bytes([
                        chunk[c * 4],
                        chunk[c * 4 + 1],
                        chunk[c * 4 + 2],
                        chunk[c * 4 + 3],
                    ]);
                    rgba[c] = (f.clamp(0.0, 1.0) * 255.0) as u8;
                }
                out.extend_from_slice(&rgba);
            }
            out
        }
    }
}

fn read_f32_accessor(accessor: &gltf::Accessor, buffers: &[&[u8]]) -> Vec<f32> {
    use gltf::accessor::{DataType, Dimensions};
    let Some(view) = accessor.view() else {
        return Vec::new();
    };
    let Some(bytes) = buffers.get(view.buffer().index()) else {
        return Vec::new();
    };
    let comps = match accessor.dimensions() {
        Dimensions::Scalar => 1,
        Dimensions::Vec2 => 2,
        Dimensions::Vec3 => 3,
        Dimensions::Vec4 => 4,
        Dimensions::Mat2 => 4,
        Dimensions::Mat3 => 9,
        Dimensions::Mat4 => 16,
    };
    let comp_size = match accessor.data_type() {
        DataType::I8 | DataType::U8 => 1,
        DataType::I16 | DataType::U16 => 2,
        DataType::U32 | DataType::F32 => 4,
    };
    let elem_size = comps * comp_size;
    let stride = view.stride().unwrap_or(elem_size);
    let base = view.offset() + accessor.offset();
    let mut out = Vec::with_capacity(accessor.count() * comps);
    for i in 0..accessor.count() {
        let start = base + i * stride;
        if start + elem_size > bytes.len() {
            break;
        }
        for c in 0..comps {
            let at = start + c * comp_size;
            let value = match accessor.data_type() {
                DataType::F32 => f32::from_le_bytes([
                    bytes[at],
                    bytes[at + 1],
                    bytes[at + 2],
                    bytes[at + 3],
                ]),
                DataType::U32 => u32::from_le_bytes([
                    bytes[at],
                    bytes[at + 1],
                    bytes[at + 2],
                    bytes[at + 3],
                ]) as f32,
                DataType::U16 => u16::from_le_bytes([bytes[at], bytes[at + 1]]) as f32,
                DataType::I16 => i16::from_le_bytes([bytes[at], bytes[at + 1]]) as f32,
                DataType::U8 => bytes[at] as f32,
                DataType::I8 => bytes[at] as i8 as f32,
            };
            out.push(value);
        }
    }
    out
}

// --- Pose evaluation & skinning -------------------------------------------

fn compute_world(model: &Model, clip: Option<&Clip>, time_secs: f32) -> Vec<[f32; 16]> {
    let mut locals: Vec<([f32; 3], [f32; 4], [f32; 3])> = model
        .nodes
        .iter()
        .map(|n| (n.translation, n.rotation, n.scale))
        .collect();

    if let Some(clip) = clip {
        for channel in &clip.channels {
            if channel.node >= locals.len() {
                continue;
            }
            let (value, comps) = sample_channel(channel, time_secs);
            match channel.prop {
                AnimProp::Translation if comps >= 3 => {
                    locals[channel.node].0 = [value[0], value[1], value[2]];
                }
                AnimProp::Rotation if comps >= 4 => {
                    locals[channel.node].1 = normalize_quat([value[0], value[1], value[2], value[3]]);
                }
                AnimProp::Scale if comps >= 3 => {
                    locals[channel.node].2 = [value[0], value[1], value[2]];
                }
                _ => {}
            }
        }
    }

    let local_matrices: Vec<[f32; 16]> = locals
        .iter()
        .map(|(t, r, s)| trs_matrix(*t, *r, *s))
        .collect();

    let mut world = vec![identity(); model.nodes.len()];
    let mut visited = vec![false; model.nodes.len()];
    let roots = if model.roots.is_empty() {
        (0..model.nodes.len()).collect::<Vec<_>>()
    } else {
        model.roots.clone()
    };
    let root_parent = identity();
    for root in roots {
        if root < model.nodes.len() {
            walk_world(root, &root_parent, &model.nodes, &local_matrices, &mut world, &mut visited);
        }
    }
    for i in 0..model.nodes.len() {
        if !visited[i] {
            walk_world(i, &root_parent, &model.nodes, &local_matrices, &mut world, &mut visited);
        }
    }
    world
}

fn walk_world(
    index: usize,
    parent: &[f32; 16],
    nodes: &[Node],
    local: &[[f32; 16]],
    world: &mut [[f32; 16]],
    visited: &mut [bool],
) {
    if index >= nodes.len() || visited[index] {
        return;
    }
    visited[index] = true;
    world[index] = mat4_mul(parent, &local[index]);
    let child_parent = world[index];
    for &child in &nodes[index].children {
        walk_world(child, &child_parent, nodes, local, world, visited);
    }
}

fn sample_channel(channel: &Channel, time_secs: f32) -> (Vec<f32>, usize) {
    let comps = match channel.prop {
        AnimProp::Rotation => 4,
        _ => 3,
    };
    let stride = if channel.interp == Interp::Cubic { comps * 3 } else { comps };
    let count = channel.times.len().min(channel.values.len() / stride.max(1));
    if count == 0 {
        return (vec![0.0; comps], comps);
    }
    let sample = |i: usize| -> Vec<f32> {
        let base = if channel.interp == Interp::Cubic {
            i * stride + comps // skip in-tangent
        } else {
            i * stride
        };
        channel.values[base..base + comps].to_vec()
    };

    if time_secs <= channel.times[0] {
        return (sample(0), comps);
    }
    if time_secs >= channel.times[count - 1] {
        return (sample(count - 1), comps);
    }
    let mut i = 0;
    while i + 1 < count && channel.times[i + 1] < time_secs {
        i += 1;
    }
    if channel.interp == Interp::Step || i + 1 >= count {
        return (sample(i), comps);
    }
    let t0 = channel.times[i];
    let t1 = channel.times[i + 1];
    let alpha = if t1 > t0 {
        ((time_secs - t0) / (t1 - t0)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let a = sample(i);
    let b = sample(i + 1);
    let mut out = vec![0.0; comps];
    for c in 0..comps {
        out[c] = a[c] + (b[c] - a[c]) * alpha;
    }
    if channel.prop == AnimProp::Rotation {
        let q = normalize_quat([out[0], out[1], out[2], out[3]]);
        out.copy_from_slice(&q);
    }
    (out, comps)
}

fn skin_into(sub: &SubMesh, skin: &Skin, world: &[[f32; 16]], out: &mut Vec<f32>) {
    let joint_matrices: Vec<[f32; 16]> = skin
        .joints
        .iter()
        .enumerate()
        .map(|(i, &joint)| {
            let inv = skin
                .inverse_bind
                .get(i)
                .copied()
                .unwrap_or_else(identity);
            let w = world.get(joint).copied().unwrap_or_else(identity);
            mat4_mul(&w, &inv)
        })
        .collect();

    for (vi, base) in sub.bind_vertices.chunks_exact(FLOATS_PER_VERTEX).enumerate() {
        let position = [base[0], base[1], base[2]];
        let normal = [base[3], base[4], base[5]];
        let joint_ids = sub.joints.get(vi).copied().unwrap_or([0, 0, 0, 0]);
        let weight = sub.weights.get(vi).copied().unwrap_or([1.0, 0.0, 0.0, 0.0]);

        let mut skinned_pos = [0.0f32; 3];
        let mut skinned_nrm = [0.0f32; 3];
        let mut total = 0.0f32;
        for k in 0..4 {
            let w = weight[k];
            if w <= 0.0 {
                continue;
            }
            let Some(jm) = joint_matrices.get(joint_ids[k] as usize) else {
                continue;
            };
            let p = transform_point(jm, position);
            let n = transform_dir(jm, normal);
            for c in 0..3 {
                skinned_pos[c] += p[c] * w;
                skinned_nrm[c] += n[c] * w;
            }
            total += w;
        }
        if total <= 0.0 {
            skinned_pos = position;
            skinned_nrm = normal;
        }
        let len_sq = skinned_nrm[0] * skinned_nrm[0]
            + skinned_nrm[1] * skinned_nrm[1]
            + skinned_nrm[2] * skinned_nrm[2];
        if len_sq > 1e-10 {
            let inv = 1.0 / len_sq.sqrt();
            for c in 0..3 {
                skinned_nrm[c] *= inv;
            }
        } else {
            skinned_nrm = normal;
        }
        out.extend_from_slice(&[
            skinned_pos[0],
            skinned_pos[1],
            skinned_pos[2],
            skinned_nrm[0],
            skinned_nrm[1],
            skinned_nrm[2],
            base[6],
            base[7],
        ]);
    }
}

// --- Matrix helpers (column-major, matching WebGPU/wgpu) --------------------

fn flatten_matrix(m: [[f32; 4]; 4]) -> [f32; 16] {
    let mut out = [0.0f32; 16];
    for col in 0..4 {
        for row in 0..4 {
            out[col * 4 + row] = m[col][row];
        }
    }
    out
}

pub fn identity() -> [f32; 16] {
    [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
}

fn mat4_mul(a: &[f32; 16], b: &[f32; 16]) -> [f32; 16] {
    let mut out = [0.0f32; 16];
    for col in 0..4 {
        for row in 0..4 {
            let mut sum = 0.0;
            for k in 0..4 {
                sum += a[k * 4 + row] * b[col * 4 + k];
            }
            out[col * 4 + row] = sum;
        }
    }
    out
}

fn trs_matrix(t: [f32; 3], q: [f32; 4], s: [f32; 3]) -> [f32; 16] {
    let [x, y, z, w] = normalize_quat(q);
    let x2 = x + x;
    let y2 = y + y;
    let z2 = z + z;
    let xx = x * x2;
    let xy = x * y2;
    let xz = x * z2;
    let yy = y * y2;
    let yz = y * z2;
    let zz = z * z2;
    let wx = w * x2;
    let wy = w * y2;
    let wz = w * z2;

    let mut m = [
        1.0 - (yy + zz),
        xy + wz,
        xz - wy,
        0.0,
        xy - wz,
        1.0 - (xx + zz),
        yz + wx,
        0.0,
        xz + wy,
        yz - wx,
        1.0 - (xx + yy),
        0.0,
        t[0],
        t[1],
        t[2],
        1.0,
    ];
    m[0] *= s[0];
    m[1] *= s[0];
    m[2] *= s[0];
    m[4] *= s[1];
    m[5] *= s[1];
    m[6] *= s[1];
    m[8] *= s[2];
    m[9] *= s[2];
    m[10] *= s[2];
    m
}

fn normalize_quat(q: [f32; 4]) -> [f32; 4] {
    let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if len > 1e-8 {
        [q[0] / len, q[1] / len, q[2] / len, q[3] / len]
    } else {
        [0.0, 0.0, 0.0, 1.0]
    }
}

fn transform_point(m: &[f32; 16], p: [f32; 3]) -> [f32; 3] {
    [
        m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12],
        m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13],
        m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14],
    ]
}

fn transform_dir(m: &[f32; 16], d: [f32; 3]) -> [f32; 3] {
    [
        m[0] * d[0] + m[4] * d[1] + m[8] * d[2],
        m[1] * d[0] + m[5] * d[1] + m[9] * d[2],
        m[2] * d[0] + m[6] * d[1] + m[10] * d[2],
    ]
}
