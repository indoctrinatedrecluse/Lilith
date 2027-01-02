use crate::mesh::{MeshBuilder, Vertex};
use glam::{Mat4, Vec2, Vec3};
use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};

pub const MAX_AVATAR_JOINTS: usize = 1024;
pub const MAT_TEXTURED: f32 = 8.0;
pub const MAT_ALPHA_TESTED: f32 = 9.0;
pub const MAT_EYE_GLOW: f32 = 10.0;

const MAX_MATERIAL_TEXTURE: u32 = 4096;
const MORPH_SIBLING_FILE: &str = "DaemonGirl_FacialExpressionMorphs.glb";
const SKIPPED_NODE_TAGS: [&str; 4] = ["lingerie", "cornea", "pubes", "shirt"];

pub struct AvatarMaterialData {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub struct PortraitFrame {
    pub center: Vec3,
    pub height: f32,
}

struct FaceMorphs {
    target_count: usize,
    names: Vec<String>,
    targets: HashMap<String, usize>,
    base: Vec<[f32; 3]>,
    deltas: Vec<[f32; 3]>,
    mapping: Vec<(u32, u32)>,
}

pub struct AvatarModel {
    pub mesh: MeshBuilder,
    pub ranges: Vec<(usize, Range<u32>)>,
    pub materials: Vec<AvatarMaterialData>,
    pub joint_bind: Vec<Mat4>,
    pub joint_names: Vec<String>,
    pub animation_names: Vec<String>,
    pub portrait: PortraitFrame,
    pub morph_names: Vec<String>,
    joint_origins: Vec<Vec3>,
    joint_parent: Vec<Option<u32>>,
    joint_order: Vec<u32>,
    morphs: Option<FaceMorphs>,
}

fn fit_image(image: image::RgbaImage, max_side: u32) -> image::RgbaImage {
    let scale = (max_side as f32 / image.width().max(image.height()) as f32).min(1.0);
    if scale >= 1.0 {
        return image;
    }
    let width = ((image.width() as f32 * scale).round() as u32).max(1);
    let height = ((image.height() as f32 * scale).round() as u32).max(1);
    image::imageops::resize(&image, width, height, image::imageops::FilterType::Lanczos3)
}

fn decode_embedded_image(blob: &[u8], texture: gltf::Texture<'_>) -> Option<image::RgbaImage> {
    if let gltf::image::Source::View { view, .. } = texture.source().source() {
        let start = view.offset();
        let end = start.saturating_add(view.length());
        let encoded = blob.get(start..end)?;
        let decoded = image::load_from_memory(encoded).ok()?;
        return Some(fit_image(decoded.to_rgba8(), MAX_MATERIAL_TEXTURE));
    }
    None
}

fn external_texture_dirs(glb_path: &str) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(env_dir) = std::env::var_os("LILITH_TEXTURES") {
        dirs.push(PathBuf::from(env_dir));
    }
    if let Some(parent) = Path::new(glb_path).parent() {
        dirs.push(parent.join("textures"));
        dirs.push(parent.to_path_buf());
    }
    dirs
}

// Some materials export with a wrong base-color slot (e.g. Thickness); recover the
// authored BaseColor map from a nearby textures directory when one exists.
fn load_external_base_color(material_name: &str, dirs: &[PathBuf]) -> Option<image::RgbaImage> {
    let stem = format!("{material_name}_BaseColor");
    for dir in dirs {
        for ext in ["tga", "png"] {
            let candidate = dir.join(format!("{stem}.{ext}"));
            let Ok(reader) = image::ImageReader::open(&candidate) else { continue };
            let Ok(decoded) = reader.decode() else { continue };
            return Some(fit_image(decoded.to_rgba8(), MAX_MATERIAL_TEXTURE));
        }
    }
    None
}

fn is_eye_material(name: &str) -> bool {
    name.to_ascii_lowercase().split('_').any(|part| part == "eyes")
}

fn read_material_image(
    material: gltf::Material<'_>,
    blob: &[u8],
    eye: bool,
    texture_dirs: &[PathBuf],
) -> (AvatarMaterialData, bool) {
    let blank = || AvatarMaterialData { width: 1, height: 1, rgba: vec![255, 255, 255, 255] };
    let material_name = material.name().unwrap_or("");
    let mut base = material
        .pbr_metallic_roughness()
        .base_color_texture()
        .filter(|info| {
            let image_name = info.texture().source().name().unwrap_or("").to_ascii_lowercase();
            !["normal", "roughness", "metallic", "thickness", "emissive"]
                .iter()
                .any(|tag| image_name.contains(tag))
        })
        .and_then(|info| decode_embedded_image(blob, info.texture()));
    if base.is_none() {
        base = load_external_base_color(material_name, texture_dirs);
    }
    let Some(mut base) = base else {
        return (blank(), false);
    };
    if eye {
        if let Some(emissive) = material.emissive_texture() {
            if let Some(mask) = decode_embedded_image(blob, emissive.texture()) {
                let mask = if mask.dimensions() == base.dimensions() {
                    mask
                } else {
                    image::imageops::resize(&mask, base.width(), base.height(), image::imageops::FilterType::Lanczos3)
                };
                for (pixel, glow) in base.pixels_mut().zip(mask.pixels()) {
                    let luma = glow[0] as f32 * 0.299 + glow[1] as f32 * 0.587 + glow[2] as f32 * 0.114;
                    pixel[3] = luma.clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
    let width = base.width();
    let height = base.height();
    (AvatarMaterialData { width, height, rgba: base.into_raw() }, true)
}

fn gothic_material_factor(name: &str, factor: [f32; 4]) -> [f32; 4] {
    let n = name.to_ascii_lowercase();
    if n.contains("body") || n.contains("head") {
        [0.56, 0.43, 0.40, factor[3]]
    } else if n.contains("coat") || n.contains("skirt") {
        [0.045, 0.022, 0.032, factor[3]]
    } else if n.contains("shirt") {
        [0.72, 0.65, 0.53, factor[3]]
    } else if n.contains("hair") {
        [0.025, 0.012, 0.025, factor[3]]
    } else if n.contains("horn") {
        [0.22, 0.035, 0.045, factor[3]]
    } else if n.contains("prop") {
        [0.68, 0.36, 0.09, factor[3]]
    } else if n.contains("lingerie") {
        [0.28, 0.018, 0.048, factor[3]]
    } else {
        factor
    }
}

fn match_morph_scale(rig: &[[f32; 3]], morph: &[[f32; 3]]) -> Option<f32> {
    if rig.len() != morph.len() || rig.is_empty() {
        return None;
    }
    let step = (rig.len() / 64).max(1);
    for scale in [1.0_f32, 0.01, 100.0] {
        let mut max_err = 0.0_f32;
        for i in (0..rig.len()).step_by(step) {
            for k in 0..3 {
                max_err = max_err.max((rig[i][k] - morph[i][k] * scale).abs());
            }
        }
        if max_err < 1e-4 {
            return Some(scale);
        }
    }
    None
}

fn morph_target_names(mesh: &gltf::Mesh<'_>) -> Vec<String> {
    mesh.extras()
        .as_ref()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(raw.get()).ok())
        .and_then(|value| value.get("targetNames").cloned())
        .and_then(|value| value.as_array().cloned())
        .map(|items| items.iter().filter_map(|item| item.as_str().map(str::to_owned)).collect())
        .unwrap_or_default()
}

// The facial-expression export shares vertex order with the rigged mesh; match its
// primitives by vertex count and base positions (its units are centimeters, 1/100).
fn load_face_morphs(morph_path: &Path, rig_prims: &[(u32, Vec<[f32; 3]>)]) -> Option<FaceMorphs> {
    if rig_prims.is_empty() || !morph_path.is_file() {
        return None;
    }
    let gltf = gltf::Gltf::open(morph_path).ok()?;
    let blob = gltf.blob.as_deref()?;
    let buffer_data = |buffer: gltf::Buffer<'_>| match buffer.source() {
        gltf::buffer::Source::Bin => Some(blob),
        gltf::buffer::Source::Uri(_) => None,
    };
    let mut result = FaceMorphs {
        target_count: 0,
        names: Vec::new(),
        targets: HashMap::new(),
        base: Vec::new(),
        deltas: Vec::new(),
        mapping: Vec::new(),
    };
    for mesh in gltf.document.meshes() {
        let names = morph_target_names(&mesh);
        if names.is_empty() {
            continue;
        }
        for primitive in mesh.primitives() {
            if primitive.mode() != gltf::mesh::Mode::Triangles {
                continue;
            }
            let reader = primitive.reader(buffer_data);
            let Some(base_positions) = reader.read_positions().map(Iterator::collect::<Vec<_>>) else { continue };
            let Some((rig_base, scale)) = rig_prims.iter().find_map(|(rig_base, rig_positions)| {
                match_morph_scale(rig_positions, &base_positions).map(|scale| (*rig_base, scale))
            }) else {
                continue;
            };
            let mut prim_deltas: Vec<Vec<[f32; 3]>> = Vec::with_capacity(names.len());
            let mut ok = true;
            for (positions, _, _) in reader.read_morph_targets() {
                let Some(displacements) = positions else { continue };
                let collected: Vec<[f32; 3]> = displacements.collect();
                if collected.len() != base_positions.len() {
                    ok = false;
                    break;
                }
                prim_deltas.push(collected);
            }
            if !ok || prim_deltas.len() != names.len() {
                continue;
            }
            if result.target_count == 0 {
                result.target_count = names.len();
                result.names = names.clone();
                for (i, name) in names.iter().enumerate() {
                    result.targets.insert(name.clone(), i);
                }
            }
            if prim_deltas.len() != result.target_count {
                continue;
            }
            let morph_offset = result.base.len() as u32;
            for (local, p) in base_positions.iter().enumerate() {
                result.base.push([p[0] * scale, p[1] * scale, p[2] * scale]);
                for deltas in &prim_deltas {
                    let d = deltas[local];
                    result.deltas.push([d[0] * scale, d[1] * scale, d[2] * scale]);
                }
                result.mapping.push((rig_base + local as u32, morph_offset + local as u32));
            }
        }
    }
    if result.mapping.is_empty() { None } else { Some(result) }
}

fn is_body_material(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.contains("body") && !n.contains("head")
}

fn node_globals(document: &gltf::Document) -> Vec<Mat4> {
    let count = document.nodes().count();
    let mut globals = vec![Mat4::IDENTITY; count];
    fn visit(node: gltf::Node<'_>, parent: Mat4, globals: &mut [Mat4]) {
        let local = Mat4::from_cols_array_2d(&node.transform().matrix());
        let world = parent * local;
        globals[node.index()] = world;
        for child in node.children() {
            visit(child, world, globals);
        }
    }
    if let Some(scene) = document.default_scene().or_else(|| document.scenes().next()) {
        for node in scene.nodes() {
            visit(node, Mat4::IDENTITY, &mut globals);
        }
    }
    globals
}

impl AvatarModel {
    /// Loads triangle primitives bound to glTF skins, excluding secondary outfits and
    /// translucent overlays that the opaque/alpha-tested pipeline cannot composite.
    pub fn load(path: &str) -> Result<Self, String> {
        let gltf = gltf::Gltf::open(path).map_err(|e| format!("glTF open failed: {e}"))?;
        let blob = gltf.blob.as_deref().ok_or("avatar GLB has no binary payload")?;
        let buffer_data = |buffer: gltf::Buffer<'_>| match buffer.source() {
            gltf::buffer::Source::Bin => Some(blob),
            gltf::buffer::Source::Uri(_) => None,
        };
        let globals = node_globals(&gltf.document);
        let texture_dirs = external_texture_dirs(path);
        let mut morph_prims: Vec<(u32, Vec<[f32; 3]>)> = Vec::new();
        let mut mesh = MeshBuilder::new();
        let mut ranges = Vec::new();
        let mut material_has_texture = Vec::new();
        let mut material_eye = Vec::new();
        let mut material_body = Vec::new();
        let mut materials = Vec::new();
        for material in gltf.document.materials() {
            let name = material.name().unwrap_or("");
            let eye = is_eye_material(name);
            let (data, has_texture) = read_material_image(material, blob, eye, &texture_dirs);
            materials.push(data);
            material_has_texture.push(has_texture);
            material_eye.push(eye);
            material_body.push(is_body_material(name));
        }
        let mut joint_bind = Vec::new();
        let mut joint_names = Vec::new();
        let mut joint_node_ids = Vec::new();
        let mut loaded_skin = None;

        for node in gltf.document.nodes() {
            let (Some(source_mesh), Some(skin)) = (node.mesh(), node.skin()) else { continue };
            let node_name = node.name().unwrap_or("").to_ascii_lowercase();
            if SKIPPED_NODE_TAGS.iter().any(|tag| node_name.contains(tag)) {
                continue;
            }
            if loaded_skin.is_some_and(|i| i != skin.index()) {
                return Err("avatar uses multiple skins; split the model into compatible skins".into());
            }
            if loaded_skin.is_none() {
                let inverse_bind: Vec<Mat4> = skin
                    .reader(buffer_data)
                    .read_inverse_bind_matrices()
                    .map(|iter| iter.map(|m| Mat4::from_cols_array_2d(&m)).collect())
                    .unwrap_or_else(|| vec![Mat4::IDENTITY; skin.joints().count()]);
                if inverse_bind.len() != skin.joints().count() {
                    return Err("skin inverse bind matrix count does not match joint count".into());
                }
                for (joint, inverse) in skin.joints().zip(inverse_bind) {
                    joint_names.push(joint.name().unwrap_or("joint").to_owned());
                    joint_node_ids.push(joint.index());
                    joint_bind.push(globals[joint.index()] * inverse);
                }
                if joint_bind.len() > MAX_AVATAR_JOINTS {
                    return Err(format!("avatar has {} joints; limit is {}", joint_bind.len(), MAX_AVATAR_JOINTS));
                }
                loaded_skin = Some(skin.index());
            }

            for primitive in source_mesh.primitives() {
                if primitive.mode() != gltf::mesh::Mode::Triangles {
                    continue;
                }
                let material = primitive.material();
                let material_index = material.index().unwrap_or_else(|| {
                    materials.push(AvatarMaterialData { width: 1, height: 1, rgba: vec![255, 255, 255, 255] });
                    material_has_texture.push(false);
                    material_eye.push(false);
                    material_body.push(false);
                    materials.len() - 1
                });
                let has_texture = material_has_texture.get(material_index).copied().unwrap_or(false);
                let eye = material_eye.get(material_index).copied().unwrap_or(false);
                let body = material_body.get(material_index).copied().unwrap_or(false);
                let blend = matches!(material.alpha_mode(), gltf::material::AlphaMode::Blend);
                let mut factor = material.pbr_metallic_roughness().base_color_factor();
                if !has_texture {
                    factor = gothic_material_factor(material.name().unwrap_or("material"), factor);
                }
                if blend && !has_texture && factor[3] < 0.5 {
                    continue;
                }
                let mat_id = if eye {
                    MAT_EYE_GLOW
                } else if has_texture && blend {
                    MAT_ALPHA_TESTED
                } else {
                    MAT_TEXTURED
                };
                let reader = primitive.reader(buffer_data);
                let positions: Vec<[f32; 3]> = reader.read_positions().ok_or("skinned primitive has no positions")?.collect();
                let normals: Vec<[f32; 3]> = reader.read_normals().map(Iterator::collect).unwrap_or_else(|| vec![[0.0, 1.0, 0.0]; positions.len()]);
                let uvs: Vec<[f32; 2]> = reader
                    .read_tex_coords(0)
                    .map(|v| v.into_f32().collect())
                    .unwrap_or_else(|| vec![[0.0; 2]; positions.len()]);
                let joints: Vec<[u16; 4]> = reader.read_joints(0).ok_or("skinned primitive has no JOINTS_0")?.into_u16().collect();
                let weights: Vec<[f32; 4]> = reader.read_weights(0).ok_or("skinned primitive has no WEIGHTS_0")?.into_f32().collect();
                if positions.len() != joints.len() || positions.len() != weights.len() {
                    return Err("skinned primitive vertex attribute counts do not match".into());
                }
                let base = mesh.verts.len() as u32;
                if material.name().unwrap_or("").to_ascii_lowercase().contains("head") {
                    morph_prims.push((base, positions.clone()));
                }
                let range_start = mesh.indices.len() as u32;
                for i in 0..positions.len() {
                    let mut position = Vec3::from_array(positions[i]);
                    let normal = Vec3::from_array(normals[i]);
                    if body {
                        // Sink skin slightly under clothing to stop torso poke-through.
                        position -= normal * 0.007;
                    }
                    let mut vertex = Vertex::new(position, normal, Vec2::from_array(uvs[i]), mat_id);
                    vertex.joints = joints[i];
                    vertex.weights = weights[i];
                    vertex.color = factor;
                    mesh.verts.push(vertex);
                }
                if let Some(indices) = reader.read_indices() {
                    mesh.indices.extend(indices.into_u32().map(|i| base + i));
                } else {
                    mesh.indices.extend((0..positions.len() as u32).map(|i| base + i));
                }
                let range_end = mesh.indices.len() as u32;
                if range_end > range_start {
                    ranges.push((material_index, range_start..range_end));
                }
            }
        }
        if mesh.verts.is_empty() || mesh.indices.is_empty() || joint_bind.is_empty() {
            return Err("no skinned triangle meshes found in the default glTF scene".into());
        }

        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = Vec3::splat(f32::NEG_INFINITY);
        for vertex in &mesh.verts {
            let p = Vec3::from_array(vertex.pos);
            let mut skinned = Vec3::ZERO;
            let sum: f32 = vertex.weights.iter().sum();
            if sum > 1e-5 {
                for i in 0..4 {
                    let joint = vertex.joints[i] as usize;
                    if vertex.weights[i] > 0.0 && joint < joint_bind.len() {
                        skinned += joint_bind[joint].transform_point3(p) * vertex.weights[i];
                    }
                }
                skinned /= sum;
            } else {
                skinned = p;
            }
            min = min.min(skinned);
            max = max.max(skinned);
        }
        let extent = max - min;
        let height = extent.y.max(1e-4);
        let center = (min + max) * 0.5;
        let normalization = Mat4::from_scale(Vec3::splat(1.55 / height)) * Mat4::from_translation(-center);
        for matrix in &mut joint_bind {
            *matrix = normalization * *matrix;
        }
        let joint_origins: Vec<Vec3> = joint_node_ids
            .iter()
            .map(|node| normalization.transform_point3(globals[*node].transform_point3(Vec3::ZERO)))
            .collect();
        let mut node_parent: Vec<Option<usize>> = vec![None; gltf.document.nodes().len()];
        for node in gltf.document.nodes() {
            for child in node.children() {
                node_parent[child.index()] = Some(node.index());
            }
        }
        let node_to_joint: HashMap<usize, u32> = joint_node_ids
            .iter()
            .enumerate()
            .map(|(i, node)| (*node, i as u32))
            .collect();
        let joint_parent: Vec<Option<u32>> = joint_node_ids
            .iter()
            .map(|node| node_parent[*node].and_then(|parent| node_to_joint.get(&parent).copied()))
            .collect();
        let mut joint_order = Vec::with_capacity(joint_bind.len());
        let mut placed = vec![false; joint_bind.len()];
        while joint_order.len() < joint_bind.len() {
            let before = joint_order.len();
            for i in 0..joint_bind.len() {
                if placed[i] {
                    continue;
                }
                if joint_parent[i].is_none_or(|parent| placed[parent as usize]) {
                    placed[i] = true;
                    joint_order.push(i as u32);
                }
            }
            if joint_order.len() == before {
                for i in 0..joint_bind.len() {
                    if !placed[i] {
                        placed[i] = true;
                        joint_order.push(i as u32);
                    }
                }
            }
        }
        let normalized_min = normalization.transform_point3(min);
        let normalized_max = normalization.transform_point3(max);
        let top = normalized_max.y;
        let waist = joint_names
            .iter()
            .position(|name| {
                let name = name.to_ascii_lowercase();
                matches!(name.as_str(), "spine_01.x" | "spine_01" | "spine_1" | "waist")
            })
            .map(|i| joint_origins[i].y)
            .unwrap_or(normalized_min.y + (top - normalized_min.y) * 0.42);
        let upper = (top - waist).max(0.1);
        let frame_bottom = waist - upper * 0.14;
        let frame_top = top + upper * 0.04;
        let portrait = PortraitFrame {
            center: Vec3::new(0.0, (frame_bottom + frame_top) * 0.5, 0.30),
            height: frame_top - frame_bottom,
        };
        let animation_names = gltf.document.animations().map(|a| a.name().unwrap_or("animation").to_owned()).collect();
        let morph_path = Path::new(path).with_file_name(MORPH_SIBLING_FILE);
        let morphs = load_face_morphs(&morph_path, &morph_prims);
        let morph_names = morphs.as_ref().map(|m| m.names.clone()).unwrap_or_default();
        Ok(Self {
            mesh,
            ranges,
            materials,
            joint_bind,
            joint_names,
            animation_names,
            portrait,
            morph_names,
            joint_origins,
            joint_parent,
            joint_order,
            morphs,
        })
    }

    /// Drives facial morph targets for the awakening expression. Eyelids stay on the
    /// bone rig so the lashes (not covered by the morph export) close with them.
    pub fn pose_face(&mut self, awaken: f32, breath: f32, eyelid: f32, sway: f32, time_s: f32) {
        let Some(m) = self.morphs.as_ref() else { return };
        let awk = awaken.clamp(0.0, 1.0);
        let lid = eyelid.clamp(0.0, 1.0);
        let wake = smoothstep(0.30, 0.88, awk);
        let drowsy = 1.0 - wake;
        let stir = smoothstep(0.16, 0.46, awk) * (1.0 - smoothstep(0.60, 0.88, awk));
        let pulse = 0.5 + 0.5 * (breath * 0.5).sin();

        // Eyes roam during idle: tiny saccades while drowsy, wider glances when awake.
        let gaze_gain = (0.25 + 0.75 * awk) * (0.20 + 0.80 * lid);
        let gaze_x = ((time_s * 0.23 + 0.7).sin() * 0.55
            + (time_s * 0.41 + 2.0).sin() * 0.30
            + sway * 0.35)
            * gaze_gain;
        let gaze_y = ((time_s * 0.19 + 1.2).sin() * 0.60 + (time_s * 0.47 + 0.3).sin() * 0.25) * gaze_gain;
        let look_left = gaze_x.max(0.0);
        let look_right = (-gaze_x).max(0.0);
        let look_up = gaze_y.max(0.0);
        let look_down = (-gaze_y).max(0.0);

        let named = [
            ("eyeWideLeft", 0.24 * wake),
            ("eyeWideRight", 0.24 * wake),
            ("eyeSquintLeft", 0.10 * wake + 0.12 * stir),
            ("eyeSquintRight", 0.10 * wake + 0.12 * stir),
            ("browInnerUp", 0.08 * drowsy + 0.26 * wake),
            ("browOuterUpLeft", 0.08 * wake),
            ("browOuterUpRight", 0.08 * wake),
            ("browDownLeft", 0.17 * stir),
            ("browDownRight", 0.17 * stir),
            ("mouthSmileLeft", 0.26 * wake),
            ("mouthSmileRight", 0.26 * wake),
            ("mouthFrownLeft", 0.06 * drowsy + 0.08 * stir),
            ("mouthFrownRight", 0.06 * drowsy + 0.08 * stir),
            ("mouthPressLeft", 0.09 * stir),
            ("mouthPressRight", 0.09 * stir),
            ("jawOpen", (0.030 + 0.028 * pulse) * awk),
            ("eyeLookDownLeft", 0.12 * (1.0 - lid) + 0.45 * look_down),
            ("eyeLookDownRight", 0.12 * (1.0 - lid) + 0.45 * look_down),
            ("eyeLookUpLeft", 0.42 * look_up),
            ("eyeLookUpRight", 0.42 * look_up),
            ("eyeLookOutLeft", 0.48 * look_left),
            ("eyeLookInRight", 0.48 * look_left),
            ("eyeLookInLeft", 0.48 * look_right),
            ("eyeLookOutRight", 0.48 * look_right),
        ];
        let active: Vec<(usize, f32)> = named
            .iter()
            .filter(|(_, w)| w.abs() > 1e-4)
            .filter_map(|(name, w)| m.targets.get(*name).map(|idx| (*idx, *w)))
            .collect();
        if active.is_empty() {
            return;
        }
        let count = m.target_count;
        for &(mesh_idx, morph_idx) in &m.mapping {
            let base = m.base[morph_idx as usize];
            let mut pos = base;
            for &(target, w) in &active {
                let d = m.deltas[morph_idx as usize * count + target];
                pos[0] += d[0] * w;
                pos[1] += d[1] * w;
                pos[2] += d[2] * w;
            }
            self.mesh.verts[mesh_idx as usize].pos = pos;
        }
    }

    pub fn joint_matrices(
        &self,
        awaken: f32,
        breath: f32,
        eyelid: f32,
        head_pitch: f32,
        sway: f32,
        time_s: f32,
    ) -> [[[f32; 4]; 4]; MAX_AVATAR_JOINTS] {
        let mut result = [Mat4::IDENTITY.to_cols_array_2d(); MAX_AVATAR_JOINTS];
        let n = self.joint_bind.len();
        let mut local = vec![Mat4::IDENTITY; n];
        let awake = awaken.clamp(0.0, 1.0);
        let lid = eyelid.clamp(0.0, 1.0);
        let breath_sin = breath.sin();
        let breath_gain = 0.88 + 0.24 * awake + 0.30 * smoothstep(0.16, 0.46, awake) * (1.0 - smoothstep(0.60, 0.88, awake));
        let breath_y = breath_sin * 0.013 * breath_gain;
        let posture = smoothstep(0.30, 0.92, awake);
        let drowsy = 1.0 - posture;
        let stir = smoothstep(0.16, 0.46, awake) * (1.0 - smoothstep(0.60, 0.88, awake));
        let motion = (0.30 + 0.70 * awake + 0.20 * stir).min(1.15);
        let idle = 0.35 + 0.65 * awake;

        // Layered head/neck idle: slow looks, drowsy bow, restless stir twitches.
        let head = (head_pitch
            + drowsy * 0.085
            + sway * 0.035
            + (time_s * 0.41 + 0.8).sin() * 0.014 * idle
            + stir * (time_s * 2.1).sin() * 0.011)
            .clamp(-0.25, 0.25);
        let head_yaw = (sway * 0.075 + (time_s * 0.31 + 0.4).sin() * 0.020 + (time_s * 0.57 + 2.2).sin() * 0.010)
            * idle
            + stir * (time_s * 1.9 + 0.7).sin() * 0.016;
        let head_roll = (sway * 0.045 + (time_s * 0.27 + 1.3).sin() * 0.016 + (time_s * 0.49 + 0.2).sin() * 0.009)
            * idle
            + drowsy * 0.070
            + stir * (time_s * 1.4 + 1.1).sin() * 0.018;
        // Slow weight shift through the spine keeps the posture alive while idle.
        let posture_lean = ((time_s * 0.21 + 0.6).sin() * 0.55 + (time_s * 0.13 + 2.1).sin() * 0.30) * 0.016
            * (0.35 + 0.65 * awake)
            + stir * (time_s * 1.7 + 0.2).sin() * 0.011;
        let slouch = drowsy * 0.030;
        let upper_lid = (1.0 - lid) * 0.34;
        let lower_lid = -(1.0 - lid) * 0.07;
        let mut shoulder_l = Vec3::ZERO;
        let mut shoulder_r = Vec3::ZERO;
        let mut elbow_l = Vec3::ZERO;
        let mut elbow_r = Vec3::ZERO;
        for (i, name) in self.joint_names.iter().enumerate() {
            match name.as_str() {
                "shoulder.l" => shoulder_l = self.joint_origins[i],
                "shoulder.r" => shoulder_r = self.joint_origins[i],
                "forearm_stretch.l" => elbow_l = self.joint_origins[i],
                "forearm_stretch.r" => elbow_r = self.joint_origins[i],
                _ => {}
            }
        }

        let pivot_rot = |i: usize, m: Mat4| {
            let pivot = self.joint_origins[i];
            Mat4::from_translation(pivot) * m * Mat4::from_translation(-pivot)
        };
        for (i, name) in self.joint_names.iter().enumerate() {
            let lower = name.to_ascii_lowercase();
            let mut pose = Mat4::IDENTITY;
            if matches!(lower.as_str(), "spine_01.x" | "spine_01" | "spine_02.x" | "spine_02" | "spine_03.x" | "spine_03") {
                // Distribute chest rise along the spine and roll the ribcage with each breath.
                let (frac_y, chest_pitch, curl, lean) = if lower.starts_with("spine_01") {
                    (0.30, 0.010, slouch * 0.40, posture_lean)
                } else if lower.starts_with("spine_02") {
                    (0.32, 0.020, slouch * 0.60, posture_lean * 0.75)
                } else {
                    (0.38, 0.032, 0.0, 0.0)
                };
                pose = Mat4::from_translation(Vec3::new(0.0, breath_y * frac_y, 0.0))
                    * pivot_rot(
                        i,
                        Mat4::from_rotation_z(lean)
                            * Mat4::from_rotation_y(lean * 0.45)
                            * Mat4::from_rotation_x(curl + breath_sin * chest_pitch * breath_gain),
                    );
            } else if lower == "breast_l" || lower == "breast_r" {
                let side = if lower.ends_with("_l") { 1.0 } else { -1.0 };
                pose = pivot_rot(
                    i,
                    Mat4::from_rotation_x(-breath_sin * 0.040 * breath_gain)
                        * Mat4::from_rotation_z(side * breath_sin * 0.012 * breath_gain),
                );
            } else if lower == "shoulder.l" || lower == "shoulder.r" {
                let side = if lower.ends_with(".l") { 1.0 } else { -1.0 };
                let lift = breath_sin * 0.030 * breath_gain;
                pose = pivot_rot(
                    i,
                    Mat4::from_rotation_z(side * lift)
                        * Mat4::from_rotation_x(slouch * 0.35 + (time_s * 0.23 + side * 0.7).sin() * 0.004 * awake),
                );
            } else if lower == "neck.x" {
                pose = pivot_rot(
                    i,
                    Mat4::from_rotation_y(head_yaw * 0.45)
                        * Mat4::from_rotation_x(head * 0.40)
                        * Mat4::from_rotation_z(-head_roll * 0.4),
                );
            } else if lower == "head.x" {
                pose = pivot_rot(
                    i,
                    Mat4::from_rotation_y(head_yaw)
                        * Mat4::from_rotation_x(head)
                        * Mat4::from_rotation_z(head_roll),
                );
            } else if lower.contains("eyelid_upper") || matches!(lower.as_str(), "eye_blink.l" | "eye_blink.r") {
                pose = pivot_rot(i, Mat4::from_rotation_x(upper_lid));
            } else if lower.contains("eyelid_lower") {
                pose = pivot_rot(i, Mat4::from_rotation_x(lower_lid));
            } else if lower == "ponytail_root" || lower == "hairlong_root" {
                let root_amp = if lower == "ponytail_root" { 1.0 } else { 0.55 };
                pose = pivot_rot(
                    i,
                    Mat4::from_rotation_z((sway * 0.07 + (time_s * 1.3).sin() * 0.025) * root_amp * motion)
                        * Mat4::from_rotation_x((time_s * 0.9 + 0.5).sin() * 0.016 * motion),
                );
            } else if lower.starts_with("eye_l") || lower.starts_with("eye_r") {
                let gazey = -head_yaw * 0.30
                    + ((time_s * 0.43 + 0.3).sin() * 0.055 + (time_s * 0.17 + 1.2).sin() * 0.045) * awake
                    + sway * 0.02;
                let gazex = ((time_s * 0.47 + 1.1).sin() * 0.028 + (time_s * 0.83 + 0.2).sin() * 0.014) * awake
                    + stir * (time_s * 1.5).sin() * 0.02;
                pose = pivot_rot(i, Mat4::from_rotation_y(gazey) * Mat4::from_rotation_x(gazex));
            } else if lower.starts_with("ear_1.") || lower.starts_with("ear_2.") {
                let side = if lower.ends_with(".l") { 1.0 } else { -1.0 };
                let twitch = ((time_s * 1.9 + side * 0.9).sin() * 0.5 + 0.5).powi(8);
                let angle = if lower.starts_with("ear_1.") {
                    side * ((time_s * 1.9 + side).sin() * 0.02 * motion + twitch * 0.14 * motion)
                } else {
                    side * (time_s * 1.9 + side).sin() * 0.03 * motion
                };
                pose = pivot_rot(i, Mat4::from_rotation_z(angle) * Mat4::from_rotation_y(angle * 0.35));
            } else if lower.starts_with("earring_") {
                pose = pivot_rot(
                    i,
                    Mat4::from_rotation_x(-head + (time_s * 2.0 + 0.7).sin() * 0.10 * motion)
                        * Mat4::from_rotation_z(sway * 0.08 * motion),
                );
            } else if lower.starts_with("tail_") {
                if let Some(segment) = trailing_segment(&lower) {
                    let amp = (0.014 + segment as f32 * 0.0016) * motion;
                    pose = pivot_rot(
                        i,
                        Mat4::from_rotation_z(
                            (time_s * 1.05 + segment as f32 * 0.38).sin() * amp + sway * 0.02 * motion,
                        ) * Mat4::from_rotation_x((time_s * 0.7 + segment as f32 * 0.3).sin() * amp * 0.5),
                    );
                }
            } else if lower.contains("hair") || lower.starts_with("ponytail_") {
                if let Some((segment, chain_phase, amp)) = hair_channel(&lower) {
                    let phase = segment as f32 * 0.52 + chain_phase;
                    let swing = ((time_s * 1.6 + phase).sin() * amp
                        + (time_s * 2.35 + phase * 1.7).sin() * amp * 0.35)
                        * motion;
                    let nod = (time_s * 1.15 + phase * 0.8).sin() * amp * 0.6 * motion;
                    pose = pivot_rot(
                        i,
                        Mat4::from_rotation_z(swing + sway * 0.022 * motion)
                            * Mat4::from_rotation_x(nod),
                    );
                }
            }
            local[i] = pose;
        }

        // Accumulate world-space poses down the skeleton so children (hair roots under
        // the head, chain segments, lashes under the lids) inherit their parents.
        let mut world = vec![Mat4::IDENTITY; n];
        for &idx in &self.joint_order {
            let i = idx as usize;
            let parent = self.joint_parent[i].map(|p| world[p as usize]).unwrap_or(Mat4::IDENTITY);
            world[i] = parent * local[i];
            result[i] = (world[i] * self.joint_bind[i]).to_cols_array_2d();
        }

        // Rest-pose the A-pose arms down at the sides with a slight forward elbow bend.
        // The arm deform bones are not parent-chained in this export, so the whole arm
        // chain gets one rigid shoulder transform and distal bones add the elbow bend.
        let arm_lower = 0.56 - breath_sin * 0.015 * breath_gain + sway * 0.006 + drowsy * 0.020;
        let elbow_bend = -0.12 - stir * 0.030 + drowsy * 0.020 + breath_sin * 0.006 * breath_gain;
        for (i, name) in self.joint_names.iter().enumerate() {
            let lower = name.to_ascii_lowercase();
            let Some((side, distal)) = arm_bone_group(&lower) else { continue };
            let pivot = if side > 0.0 { shoulder_l } else { shoulder_r };
            let mut m = Mat4::from_translation(Vec3::new(0.0, breath_y * 0.95, 0.0))
                * Mat4::from_translation(pivot)
                * Mat4::from_rotation_z(-side * arm_lower)
                * Mat4::from_translation(-pivot);
            if distal {
                let elbow = if side > 0.0 { elbow_l } else { elbow_r };
                m = m
                    * Mat4::from_translation(elbow)
                    * Mat4::from_rotation_x(elbow_bend)
                    * Mat4::from_translation(-elbow);
            }
            world[i] = m;
            result[i] = (m * self.joint_bind[i]).to_cols_array_2d();
        }
        result
    }
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let span = edge1 - edge0;
    if span <= 0.0 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / span).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Classifies arm/hand/finger joints as (side: +1 left, -1 right, distal forearm-or-hand).
fn arm_bone_group(name: &str) -> Option<(f32, bool)> {
    let side = if name.ends_with(".l") || name.ends_with("_l") {
        1.0
    } else if name.ends_with(".r") || name.ends_with("_r") {
        -1.0
    } else {
        return None;
    };
    if name.starts_with("arm_stretch.")
        || name.starts_with("c_arm_twist_offset")
        || name.starts_with("upperarm_")
    {
        Some((side, false))
    } else if name.starts_with("forearm_")
        || name.starts_with("lowerarm_")
        || name.starts_with("hand")
        || name.starts_with("thumb")
        || name.starts_with("index")
        || name.starts_with("middle")
        || name.starts_with("ring")
        || name.starts_with("pinky")
        || name.starts_with("c_thumb")
        || name.starts_with("c_index")
        || name.starts_with("c_middle")
        || name.starts_with("c_ring")
        || name.starts_with("c_pinky")
    {
        Some((side, true))
    } else {
        None
    }
}

fn trailing_segment(name: &str) -> Option<u32> {
    let trimmed = name.trim_end_matches(|c: char| c.is_ascii_digit());
    if trimmed.len() == name.len() {
        return None;
    }
    name[trimmed.len()..].parse::<u32>().ok()
}

/// Returns (segment, chain phase offset, per-bone amplitude) for hair/ponytail chains.
fn hair_channel(name: &str) -> Option<(u32, f32, f32)> {
    let segment = trailing_segment(name)?;
    let phase = if name.starts_with("ponytail") {
        if name.contains("_l_") { 0.15 } else if name.contains("_r_") { 0.95 } else { 0.5 }
    } else if name.contains("left") {
        0.0
    } else if name.contains("right") {
        1.15
    } else if name.contains("middle") {
        0.55
    } else if name.contains("ahoge") {
        0.3
    } else {
        0.8
    };
    let amp = if name.starts_with("ponytail") {
        0.022 + segment as f32 * 0.0050
    } else if name.contains("back") {
        0.016 + segment as f32 * 0.0040
    } else if name.contains("ahoge") {
        0.018 + segment as f32 * 0.0040
    } else if name.contains("left") || name.contains("right") {
        0.013 + segment as f32 * 0.0032
    } else {
        0.014 + segment as f32 * 0.0034
    };
    Some((segment, phase, amp))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn avatar_joint_palette_is_padded_with_identity_matrices() {
        let avatar = AvatarModel {
            mesh: MeshBuilder::new(),
            ranges: Vec::new(),
            materials: Vec::new(),
            joint_bind: vec![Mat4::from_translation(Vec3::X)],
            joint_names: vec!["root".into()],
            animation_names: Vec::new(),
            portrait: PortraitFrame { center: Vec3::ZERO, height: 1.0 },
            morph_names: Vec::new(),
            joint_origins: vec![Vec3::ZERO],
            joint_parent: vec![None],
            joint_order: vec![0],
            morphs: None,
        };
        let palette = avatar.joint_matrices(0.5, 1.0, 0.5, 0.0, 0.0, 0.0);
        assert_eq!(palette.len(), MAX_AVATAR_JOINTS);
        assert_eq!(palette[1], Mat4::IDENTITY.to_cols_array_2d());
    }

    #[test]
    fn eye_materials_are_detected_by_name_token() {
        assert!(is_eye_material("DaemonGirl_Eyes"));
        assert!(!is_eye_material("Eyeshadow"));
    }
}
