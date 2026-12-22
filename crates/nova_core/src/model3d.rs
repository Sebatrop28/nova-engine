use base64::{engine::general_purpose::STANDARD, Engine};
use glam::{Mat4, Vec3};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Cursor, Write},
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub struct ModelAsset3d {
    pub path: String,
}

impl ModelAsset3d {
    pub fn format(&self) -> Result<ModelFormat3d, String> {
        if !portable_path(&self.path) {
            return Err(format!("invalid model asset path {:?}", self.path));
        }
        ModelFormat3d::of(Path::new(&self.path))
    }

    pub fn inspect(&self, root: &Path) -> Result<ModelInfo3d, String> {
        let format = self.format()?;
        let path = asset_path(root, &self.path)?;
        read_asset(&path, format, AssetUse::Model).map(|asset| asset.info)
    }

    pub fn inspect_animation(&self, root: &Path) -> Result<ModelInfo3d, String> {
        let path = asset_path(root, &self.path)?;
        read_asset(&path, self.format()?, AssetUse::Animation).map(|asset| asset.info)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ModelFormat3d {
    Glb,
    Gltf,
    Obj,
}

impl ModelFormat3d {
    pub const EXTENSIONS: &[&str] = &["glb", "gltf", "obj"];

    fn of(path: &Path) -> Result<Self, String> {
        match path.extension().and_then(|ext| ext.to_str()) {
            Some(ext) if ext.eq_ignore_ascii_case("glb") => Ok(Self::Glb),
            Some(ext) if ext.eq_ignore_ascii_case("gltf") => Ok(Self::Gltf),
            Some(ext) if ext.eq_ignore_ascii_case("obj") => Ok(Self::Obj),
            _ => Err("expected a .glb, .gltf or .obj model".into()),
        }
    }

    fn extension(self) -> &'static str {
        match self {
            Self::Glb => "glb",
            Self::Gltf => "gltf",
            Self::Obj => "obj",
        }
    }

    pub fn supports_animation(self) -> bool {
        !matches!(self, Self::Obj)
    }
}

#[derive(Debug)]
pub struct ModelInfo3d {
    pub clips: BTreeMap<usize, Option<String>>,
    pub triangles: Vec<PreviewTriangle3d>,
    pub bounds: [Vec3; 2],
}

#[derive(Debug)]
pub struct PreviewTriangle3d {
    pub vertices: [Vec3; 3],
    pub color: [f32; 4],
}

impl Default for ModelInfo3d {
    fn default() -> Self {
        Self {
            clips: BTreeMap::new(),
            triangles: Vec::new(),
            bounds: [Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)],
        }
    }
}

impl ModelInfo3d {
    fn add(&mut self, vertices: [Vec3; 3], color: [f32; 4]) -> Result<(), String> {
        for point in vertices {
            if !point.is_finite() {
                return Err("model contains a non-finite vertex".into());
            }
            self.bounds[0] = self.bounds[0].min(point);
            self.bounds[1] = self.bounds[1].max(point);
        }
        if self.triangles.len() < 8_000 {
            self.triangles.push(PreviewTriangle3d { vertices, color });
        }
        Ok(())
    }
}

pub fn import_model(root: &Path, source: &Path) -> Result<(ModelAsset3d, ModelInfo3d), String> {
    import_asset(root, source, AssetUse::Model)
}

pub fn import_animation(root: &Path, source: &Path) -> Result<(ModelAsset3d, ModelInfo3d), String> {
    import_asset(root, source, AssetUse::AnimationImport)
}

#[derive(Clone, Copy, PartialEq)]
enum AssetUse {
    Model,
    Animation,
    AnimationImport,
}

struct ReadAsset {
    info: ModelInfo3d,
    dependencies: BTreeSet<String>,
    normalized: Option<Vec<u8>>,
}

fn import_asset(
    root: &Path,
    source: &Path,
    asset_use: AssetUse,
) -> Result<(ModelAsset3d, ModelInfo3d), String> {
    let format = ModelFormat3d::of(source)?;
    let parent = source.parent().ok_or("model has no containing directory")?;
    let stem = source
        .file_stem()
        .and_then(|stem| stem.to_str())
        .filter(|stem| !stem.is_empty())
        .ok_or("model filename must be valid UTF-8")?;
    let ReadAsset {
        info,
        dependencies,
        normalized,
    } = read_asset(source, format, asset_use)?;
    let slug: String = stem
        .chars()
        .take(64)
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let models = root.join("models");
    fs::create_dir_all(root).map_err(|error| file_error(root, error))?;
    match fs::create_dir(&models) {
        Ok(()) => {}
        Err(error)
            if error.kind() == io::ErrorKind::AlreadyExists
                && fs::symlink_metadata(&models).is_ok_and(|metadata| metadata.is_dir()) => {}
        Err(error) => return Err(file_error(&models, error)),
    }
    let (name, directory) = (1..)
        .find_map(|index| {
            let name = format!("model-{slug}-{index}");
            let directory = models.join(&name);
            match fs::create_dir(&directory) {
                Ok(()) => Some(Ok((name, directory))),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => None,
                Err(error) => Some(Err(file_error(&directory, error))),
            }
        })
        .expect("model indices are unbounded")?;
    let filename = (1..)
        .map(|index| format!("nova-model-{index}.{}", format.extension()))
        .find(|name| {
            dependencies.iter().all(|dependency| {
                !dependency
                    .split('/')
                    .next()
                    .unwrap_or_default()
                    .eq_ignore_ascii_case(name)
            })
        })
        .expect("model indices are unbounded");
    let copied = (|| {
        for relative in dependencies {
            let input = asset_path(parent, &relative)?;
            let output = directory.join(relative);
            let parent = output.parent().expect("dependency has a parent");
            fs::create_dir_all(parent).map_err(|error| file_error(parent, error))?;
            copy_new(&input, &output)?;
        }
        let output = directory.join(&filename);
        if let Some(bytes) = normalized {
            fs::File::create_new(&output)
                .and_then(|mut file| file.write_all(&bytes))
                .map_err(|error| file_error(&output, error))
        } else {
            copy_new(source, &output)
        }
    })();
    if let Err(error) = copied {
        let _ = fs::remove_dir_all(&directory);
        return Err(error);
    }
    Ok((
        ModelAsset3d {
            path: format!("models/{name}/{filename}"),
        },
        info,
    ))
}

fn copy_new(source: &Path, output: &Path) -> Result<(), String> {
    let mut reader = fs::File::open(source).map_err(|error| file_error(source, error))?;
    let mut writer = fs::File::create_new(output).map_err(|error| file_error(output, error))?;
    io::copy(&mut reader, &mut writer).map_err(|error| file_error(output, error))?;
    Ok(())
}

fn read_asset(
    path: &Path,
    format: ModelFormat3d,
    asset_use: AssetUse,
) -> Result<ReadAsset, String> {
    if asset_use != AssetUse::Model && !format.supports_animation() {
        return Err("external animation clips must use a glTF or GLB asset".into());
    }
    let bytes = fs::read(path).map_err(|error| file_error(path, error))?;
    if format == ModelFormat3d::Obj {
        let mut info = ModelInfo3d::default();
        for mesh in obj_meshes(&bytes)? {
            for triangle in mesh.indices.as_chunks::<3>().0 {
                let vertices = std::array::from_fn(|i| {
                    let start = triangle[i] as usize * 3;
                    Vec3::from_slice(&mesh.positions[start..start + 3])
                });
                info.add(vertices, [0.78, 0.78, 0.82, 1.0])?;
            }
        }
        return Ok(ReadAsset {
            info,
            dependencies: BTreeSet::new(),
            normalized: None,
        });
    }
    if (format == ModelFormat3d::Glb) != bytes.starts_with(b"glTF") {
        return Err("model bytes do not match the GLB/glTF file extension".into());
    }
    let mut gltf = gltf::Gltf::from_slice(&bytes).map_err(|error| error.to_string())?;
    let normalized = if asset_use == AssetUse::AnimationImport && gltf.scenes().next().is_none() {
        let root = gltf.document.into_json();
        let (document, bytes) = animation_scene(root, format, gltf.blob.as_deref())?;
        gltf.document = document;
        Some(bytes)
    } else {
        None
    };
    for mesh in gltf.meshes() {
        for primitive in mesh.primitives() {
            let mode = primitive.mode();
            if matches!(
                mode,
                gltf::mesh::Mode::LineLoop | gltf::mesh::Mode::TriangleFan
            ) {
                return Err(format!("unsupported glTF primitive mode {mode:?}"));
            }
        }
    }
    let root = path.parent().ok_or("model has no containing directory")?;
    let mut dependencies = BTreeSet::new();
    let mut buffers = Vec::new();
    for buffer in gltf.buffers() {
        let data = match buffer.source() {
            gltf::buffer::Source::Bin => gltf.blob.clone().ok_or("missing GLB binary chunk")?,
            gltf::buffer::Source::Uri(uri) => {
                if let Some(data) = data_uri(uri)? {
                    data
                } else {
                    let relative = dependency_path(uri)?;
                    let file = asset_path(root, &relative)?;
                    dependencies.insert(relative);
                    fs::read(&file).map_err(|error| file_error(&file, error))?
                }
            }
        };
        if data.len() < buffer.length() {
            return Err("model buffer is shorter than declared".into());
        }
        buffers.push(data);
    }
    for image in gltf.images() {
        if let gltf::image::Source::Uri { uri, .. } = image.source() {
            if data_uri(uri)?.is_none() {
                let relative = dependency_path(uri)?;
                asset_path(root, &relative)?;
                dependencies.insert(relative);
            }
        }
    }
    let mut info = ModelInfo3d::default();
    if asset_use != AssetUse::Model {
        let mut nodes = BTreeSet::new();
        let mut pending: Vec<_> = gltf.scenes().flat_map(|scene| scene.nodes()).collect();
        while let Some(node) = pending.pop() {
            if nodes.insert(node.index()) {
                pending.extend(node.children());
            }
        }
        info.clips = gltf
            .animations()
            .filter(|clip| {
                clip.channels().any(|channel| {
                    let reader =
                        channel.reader(|buffer| buffers.get(buffer.index()).map(Vec::as_slice));
                    nodes.contains(&channel.target().node().index())
                        && channel.sampler().input().sparse().is_none()
                        && reader
                            .read_inputs()
                            .is_some_and(|mut inputs| inputs.next().is_some())
                        && reader.read_outputs().is_some()
                })
            })
            .map(|clip| (clip.index(), clip.name().map(str::to_owned)))
            .collect();
        if info.clips.is_empty() {
            return Err("file contains no playable glTF animation clips".into());
        }
        return Ok(ReadAsset {
            info,
            dependencies,
            normalized,
        });
    }
    let scene = gltf
        .default_scene()
        .or_else(|| gltf.scenes().next())
        .ok_or("model has no scene")?;
    let mut scene_nodes = BTreeSet::new();
    let mut ancestors = BTreeSet::new();
    for node in scene.nodes() {
        visit(
            node,
            Mat4::IDENTITY,
            &buffers,
            &mut ancestors,
            &mut scene_nodes,
            &mut info,
        )?;
    }
    if info.triangles.is_empty() {
        return Err("model scene contains no triangle meshes".into());
    }
    info.clips = gltf
        .animations()
        .filter(|clip| {
            clip.channels()
                .any(|channel| scene_nodes.contains(&channel.target().node().index()))
        })
        .map(|clip| (clip.index(), clip.name().map(str::to_owned)))
        .collect();
    Ok(ReadAsset {
        info,
        dependencies,
        normalized,
    })
}

fn animation_scene(
    mut root: gltf::json::Root,
    format: ModelFormat3d,
    blob: Option<&[u8]>,
) -> Result<(gltf::Document, Vec<u8>), String> {
    let children: BTreeSet<_> = root
        .nodes
        .iter()
        .flat_map(|node| node.children.iter().flatten().map(|child| child.value()))
        .collect();
    let roots = root
        .nodes
        .iter()
        .enumerate()
        .filter(|(index, _)| !children.contains(index))
        .map(|(index, _)| gltf::json::Index::new(index as u32))
        .collect();
    root.scenes.push(gltf::json::Scene {
        nodes: roots,
        extensions: None,
        extras: Default::default(),
        name: None,
    });
    root.scene = Some(gltf::json::Index::new(0));
    let json = root.to_vec().map_err(|error| error.to_string())?;
    let bytes = if format == ModelFormat3d::Glb {
        gltf::binary::Glb {
            header: gltf::binary::Header {
                magic: *b"glTF",
                version: 2,
                length: 0,
            },
            json: json.into(),
            bin: blob.map(std::borrow::Cow::Borrowed),
        }
        .to_vec()
        .map_err(|error| error.to_string())?
    } else {
        json
    };
    let document = gltf::Document::from_json(root).map_err(|error| error.to_string())?;
    Ok((document, bytes))
}

fn visit(
    node: gltf::Node<'_>,
    parent: Mat4,
    buffers: &[Vec<u8>],
    ancestors: &mut BTreeSet<usize>,
    scene_nodes: &mut BTreeSet<usize>,
    info: &mut ModelInfo3d,
) -> Result<(), String> {
    if ancestors.len() >= 256 || !ancestors.insert(node.index()) {
        return Err("model node hierarchy is too deep or cyclic".into());
    }
    scene_nodes.insert(node.index());
    let transform = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
    if let Some(mesh) = node.mesh() {
        for primitive in mesh.primitives() {
            use gltf::mesh::Mode;
            if !matches!(primitive.mode(), Mode::Triangles | Mode::TriangleStrip) {
                continue;
            }
            let reader = primitive.reader(|buffer| buffers.get(buffer.index()).map(Vec::as_slice));
            let positions: Vec<_> = reader
                .read_positions()
                .ok_or("model mesh has missing or invalid vertex positions")?
                .map(|point| transform.transform_point3(Vec3::from_array(point)))
                .collect();
            let indices: Vec<usize> = if primitive.indices().is_some() {
                reader
                    .read_indices()
                    .ok_or("model mesh has invalid indices")?
                    .into_u32()
                    .map(|index| index as usize)
                    .collect()
            } else {
                (0..positions.len()).collect()
            };
            if indices.iter().any(|&index| index >= positions.len()) {
                return Err("model mesh index is out of range".into());
            }
            let color = primitive
                .material()
                .pbr_metallic_roughness()
                .base_color_factor();
            if primitive.mode() == Mode::Triangles {
                for triangle in indices.as_chunks::<3>().0 {
                    info.add(
                        [
                            positions[triangle[0]],
                            positions[triangle[1]],
                            positions[triangle[2]],
                        ],
                        color,
                    )?;
                }
            } else {
                for (index, triangle) in indices.windows(3).enumerate() {
                    let swap = index % 2;
                    info.add(
                        [
                            positions[triangle[swap]],
                            positions[triangle[1 - swap]],
                            positions[triangle[2]],
                        ],
                        color,
                    )?;
                }
            }
        }
    }
    for child in node.children() {
        visit(child, transform, buffers, ancestors, scene_nodes, info)?;
    }
    ancestors.remove(&node.index());
    Ok(())
}

pub fn obj_meshes(bytes: &[u8]) -> Result<Vec<tobj::Mesh>, String> {
    let (models, _) = tobj::load_obj_buf(&mut Cursor::new(bytes), &tobj::GPU_LOAD_OPTIONS, |_| {
        Ok((Vec::new(), Default::default()))
    })
    .map_err(|error| error.to_string())?;
    let meshes: Vec<_> = models
        .into_iter()
        .map(|model| model.mesh)
        .filter(|mesh| !mesh.indices.is_empty())
        .collect();
    if meshes.is_empty() {
        return Err("OBJ contains no triangle meshes".into());
    }
    for mesh in &meshes {
        if !mesh.positions.iter().all(|value| value.is_finite())
            || mesh
                .indices
                .iter()
                .any(|&index| index as usize >= mesh.positions.len() / 3)
        {
            return Err("OBJ mesh has invalid positions or indices".into());
        }
    }
    Ok(meshes)
}

fn portable_path(path: &str) -> bool {
    path.split('/').all(|part| {
        !part.is_empty()
            && !part.ends_with(['.', ' '])
            && !part
                .chars()
                .any(|c| c.is_control() || "\\:?#*<>|\"".contains(c))
    })
}

fn asset_path(root: &Path, relative: &str) -> Result<PathBuf, String> {
    if !portable_path(relative) {
        return Err(format!("invalid model asset path {relative:?}"));
    }
    let path = nova_assets::resolve_legacy_texture_path(root, relative)
        .map_err(|error| error.to_string())?;
    if !path.is_file() {
        return Err(format!("model file not found: {}", path.display()));
    }
    Ok(path)
}

fn dependency_path(uri: &str) -> Result<String, String> {
    let path = percent_encoding::percent_decode_str(uri)
        .decode_utf8()
        .map_err(|error| error.to_string())?;
    let segments = path.split('/');
    if segments.clone().next_back() == Some(".")
        || segments
            .clone()
            .any(|part| part != "." && !portable_path(part))
    {
        return Err(format!(
            "invalid model dependency {uri:?}: reference must stay beside or below the model"
        ));
    }
    Ok(segments
        .filter(|&part| part != ".")
        .collect::<Vec<_>>()
        .join("/"))
}

fn data_uri(uri: &str) -> Result<Option<Vec<u8>>, String> {
    let Some(uri) = uri.strip_prefix("data:") else {
        return Ok(None);
    };
    let (header, body) = uri.split_once(',').ok_or("malformed glTF data URI")?;
    if !header.ends_with(";base64") {
        return Err("glTF embedded data must use base64".into());
    }
    STANDARD
        .decode(body)
        .map(Some)
        .map_err(|error| error.to_string())
}

fn file_error(path: &Path, error: io::Error) -> String {
    format!("{}: {error}", path.display())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document(buffer: &str) -> String {
        format!(
            r#"{{
          "asset": {{"version": "2.0"}},
          "buffers": [{{"byteLength": 36{buffer}}}],
          "bufferViews": [{{"buffer": 0, "byteLength": 36}}],
          "accessors": [{{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0, 0, 0], "max": [1, 1, 0]}}],
          "meshes": [{{"primitives": [{{"attributes": {{"POSITION": 0}}}}]}}],
          "nodes": [{{"mesh": 0}}], "scenes": [{{"nodes": [0]}}], "scene": 0
        }}"#
        )
    }

    fn triangle() -> Vec<u8> {
        [0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0]
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect()
    }

    #[test]
    fn imports_gltf_dependencies_and_keeps_imports_independent() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("Level.gltf");
        let root = temp.path().join("assets");
        let sub = temp.path().join("sub");
        fs::create_dir(&sub).unwrap();
        fs::write(sub.join("mesh data.bin"), triangle()).unwrap();
        fs::write(&source, document(r#", "uri": "sub/mesh%20data.bin""#)).unwrap();
        let (model, info) = import_model(&root, &source).unwrap();
        assert_eq!(info.triangles.len(), 1);
        assert_eq!(info.bounds, [Vec3::ZERO, Vec3::new(1.0, 1.0, 0.0)]);
        assert!(root
            .join(&model.path)
            .with_file_name("sub")
            .join("mesh data.bin")
            .is_file());
        assert_ne!(import_model(&root, &source).unwrap().0, model);
        fs::remove_dir_all(sub).unwrap();
        assert_eq!(model.inspect(&root).unwrap().triangles.len(), 1);
    }

    #[test]
    fn imports_gltf_dependencies_with_current_directory_segments() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("Level.gltf");
        let root = temp.path().join("assets");
        fs::write(temp.path().join("mesh.bin"), triangle()).unwrap();
        fs::write(&source, document(r#", "uri": "./mesh.bin""#)).unwrap();

        let (model, _) = import_model(&root, &source).unwrap();
        assert!(root.join(&model.path).with_file_name("mesh.bin").is_file());
        assert_eq!(model.inspect(&root).unwrap().triangles.len(), 1);
    }

    #[test]
    fn rejects_primitive_modes_unsupported_by_bevy_even_with_valid_triangles() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("Level.gltf");
        let root = temp.path().join("assets");
        fs::write(temp.path().join("mesh.bin"), triangle()).unwrap();
        for (mode, name) in [(2, "LineLoop"), (6, "TriangleFan")] {
            let model = document(r#", "uri": "mesh.bin""#).replace(
                r#"{"attributes": {"POSITION": 0}}"#,
                &format!(
                    r#"{{"attributes": {{"POSITION": 0}}}}, {{"attributes": {{"POSITION": 0}}, "mode": {mode}}}"#
                ),
            );
            fs::write(&source, model).unwrap();
            assert!(import_model(&root, &source)
                .unwrap_err()
                .contains(&format!("unsupported glTF primitive mode {name}")));
        }
    }

    #[test]
    fn lists_only_clips_targeting_nodes_in_the_displayed_scene() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("Level.gltf");
        let mut bytes = triangle();
        bytes.extend([0.0_f32, 1.0, 2.0].into_iter().flat_map(f32::to_le_bytes));
        fs::write(temp.path().join("mesh.bin"), bytes).unwrap();
        fs::write(
            &source,
            r#"{
                "asset": {"version": "2.0"},
                "buffers": [{"byteLength": 48, "uri": "mesh.bin"}],
                "bufferViews": [{"buffer": 0, "byteLength": 36}, {"buffer": 0, "byteOffset": 36, "byteLength": 12}],
                "accessors": [
                    {"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0, 0, 0], "max": [1, 1, 0]},
                    {"bufferView": 1, "componentType": 5126, "count": 3, "type": "SCALAR", "min": [0], "max": [2]}
                ],
                "meshes": [{"primitives": [{"attributes": {"POSITION": 0}}]}],
                "nodes": [{"mesh": 0}, {"children": [2]}, {"mesh": 0}],
                "scenes": [{"nodes": [0]}, {"nodes": [1]}], "scene": 1,
                "animations": [
                    {"name": "Other scene", "samplers": [{"input": 1, "output": 0}], "channels": [
                        {"sampler": 0, "target": {"node": 0, "path": "translation"}}
                    ]},
                    {"name": "Displayed child", "samplers": [{"input": 1, "output": 0}], "channels": [
                        {"sampler": 0, "target": {"node": 2, "path": "translation"}}
                    ]},
                    {"samplers": [{"input": 1, "output": 0}], "channels": [
                        {"sampler": 0, "target": {"node": 0, "path": "translation"}},
                        {"sampler": 0, "target": {"node": 2, "path": "translation"}}
                    ]}
                ]
            }"#,
        )
        .unwrap();

        let (_, info) = import_model(&temp.path().join("assets"), &source).unwrap();
        assert_eq!(info.clips.len(), 2);
        assert_eq!(
            info.clips.get(&1).and_then(Option::as_deref),
            Some("Displayed child")
        );
        assert_eq!(info.clips.get(&2), Some(&None));
    }

    #[test]
    fn custom_clips_require_a_channel_with_dense_timestamps() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("animation.gltf");
        let root = temp.path().join("assets");
        let mut bytes = triangle();
        bytes.extend([0.0_f32, 0.0, 0.0].into_iter().flat_map(f32::to_le_bytes));
        bytes.extend([0, 1, 2, 0]);
        bytes.extend([0.0_f32, 1.0, 2.0].into_iter().flat_map(f32::to_le_bytes));
        fs::write(temp.path().join("animation.bin"), bytes).unwrap();
        let document = r#"{
            "asset": {"version": "2.0"},
            "buffers": [{"byteLength": 64, "uri": "animation.bin"}],
            "bufferViews": [
                {"buffer": 0, "byteLength": 36},
                {"buffer": 0, "byteOffset": 36, "byteLength": 12},
                {"buffer": 0, "byteOffset": 48, "byteLength": 3},
                {"buffer": 0, "byteOffset": 52, "byteLength": 12}
            ],
            "accessors": [
                {"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"},
                {"bufferView": 1, "componentType": 5126, "count": 3, "type": "SCALAR", "min": [0], "max": [2],
                 "sparse": {"count": 3, "indices": {"bufferView": 2, "componentType": 5121}, "values": {"bufferView": 3}}},
                {"bufferView": 3, "componentType": 5126, "count": 3, "type": "SCALAR", "min": [0], "max": [2]}
            ],
            "nodes": [{"name": "Root"}],
            "animations": [{"samplers": [{"input": 1, "output": 0}], "channels": [
                {"sampler": 0, "target": {"node": 0, "path": "translation"}}
            ]}]
        }"#;
        fs::write(&source, document).unwrap();
        assert_eq!(
            import_animation(&root, &source).unwrap_err(),
            "file contains no playable glTF animation clips"
        );
        fs::write(&source, document.replace("\"input\": 1", "\"input\": 2")).unwrap();
        let (asset, info) = import_animation(&root, &source).unwrap();
        assert_eq!(info.clips.keys().copied().collect::<Vec<_>>(), [0]);
        assert_eq!(asset.inspect_animation(&root).unwrap().clips, info.clips);
    }

    #[test]
    fn accepts_binary_glb_and_rejects_mislabeled_or_escaping_files() {
        let temp = tempfile::tempdir().unwrap();
        let mut json = document("").into_bytes();
        json.resize(json.len().next_multiple_of(4), b' ');
        let buffer = triangle();
        let mut glb = b"glTF".to_vec();
        glb.extend(2u32.to_le_bytes());
        glb.extend(((json.len() + buffer.len() + 28) as u32).to_le_bytes());
        glb.extend((json.len() as u32).to_le_bytes());
        glb.extend(b"JSON");
        glb.extend(json);
        glb.extend((buffer.len() as u32).to_le_bytes());
        glb.extend(b"BIN\0");
        glb.extend(buffer);
        let root = temp.path().join("assets");
        let source = temp.path().join("Hero.GLB");
        fs::write(&source, glb).unwrap();
        let (model, _) = import_model(&root, &source).unwrap();
        assert!(model.path.ends_with(".glb"));
        let source = temp.path().join("invalid.gltf");
        fs::write(&source, document(r#", "uri": "%2e%2e/mesh.bin""#)).unwrap();
        assert!(import_model(&root, &source)
            .unwrap_err()
            .contains("invalid model dependency"));
        assert!(ModelAsset3d {
            path: "../Hero.glb".into()
        }
        .format()
        .is_err());
        fs::write(&source, b"glTF").unwrap();
        assert!(import_model(&root, &source)
            .unwrap_err()
            .contains("file extension"));
    }

    #[test]
    fn triangulates_obj_and_rejects_missing_faces() {
        let meshes = obj_meshes(b"v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf 1 2 3 4\n").unwrap();
        assert_eq!(meshes[0].indices.len(), 6);
        assert!(obj_meshes(b"v 0 0 0\n").is_err());
    }
}
