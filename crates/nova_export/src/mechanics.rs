use crate::{at, require_file, ExportError, PackagedPaths};
use nova_core::{
    resolve_mechanic_def, validate_attachment_against_def, validate_mechanic_defs, MechanicDef,
    MechanicScriptSource, Scene,
};
use nova_scripting::validate_mechanic_source;
use std::{
    collections::{BTreeSet, HashSet},
    fs,
    path::{Path, PathBuf},
};

pub(crate) fn validate_project_mechanics(
    project_root: &Path,
    defs: &[MechanicDef],
    copied_files: &HashSet<PathBuf>,
    packaged: Option<&PackagedPaths<'_>>,
) -> Result<(), ExportError> {
    validate_mechanic_defs(defs)
        .map_err(|error| ExportError(format!("project mechanics: {error}")))?;
    for def in defs {
        let context = format!("project mechanic {:?}", def.id);
        validate_mechanic_def_source(def, None, project_root, copied_files, packaged, &context)?;
    }
    Ok(())
}

pub(crate) fn validate_scene_mechanics(
    scene_path: &Path,
    project_root: &Path,
    scene: &Scene,
    project_defs: &[MechanicDef],
    copied_files: &HashSet<PathBuf>,
    packaged: Option<&PackagedPaths<'_>>,
) -> Result<(), ExportError> {
    let scene_dir = scene_path.parent().expect("scene has a parent");
    validate_mechanic_defs(&scene.mechanics).map_err(|error| {
        ExportError(format!(
            "scene {}, local mechanics: {error}",
            scene_path.display()
        ))
    })?;
    for def in &scene.mechanics {
        let context = format!(
            "scene {}, local mechanic {:?}",
            scene_path.display(),
            def.id
        );
        validate_mechanic_def_source(
            def,
            Some(scene_dir),
            project_root,
            copied_files,
            packaged,
            &context,
        )?;
    }

    for attachment in &scene.world_mechanics {
        let context = format!(
            "scene {}, world mechanic {:?}",
            scene_path.display(),
            attachment.mechanic_id
        );
        let def = resolve_mechanic_def(&attachment.mechanic_id, &scene.mechanics, project_defs)
            .ok_or_else(|| {
                ExportError(format!(
                    "{context}: unknown mechanic ID {:?}",
                    attachment.mechanic_id
                ))
            })?;
        validate_attachment_against_def(attachment, def, true)
            .map_err(|error| ExportError(format!("{context}: {error}")))?;
    }

    for entity in scene.entities() {
        for attachment in &entity.mechanics {
            let context = format!(
                "scene {}, mechanic {:?} on entity {}",
                scene_path.display(),
                attachment.mechanic_id,
                entity.id()
            );
            let def = resolve_mechanic_def(&attachment.mechanic_id, &scene.mechanics, project_defs)
                .ok_or_else(|| {
                    ExportError(format!(
                        "{context}: unknown mechanic ID {:?}",
                        attachment.mechanic_id
                    ))
                })?;
            validate_attachment_against_def(attachment, def, false)
                .map_err(|error| ExportError(format!("{context}: {error}")))?;
        }
    }

    Ok(())
}

/// Collects project-relative paths for all file-backed mechanic scripts referenced
/// by project definitions or the given scene's local definitions.
pub(crate) fn collect_wasm_mechanic_scripts(
    project_root: &Path,
    scene_dir_rel: &str,
    scene: &Scene,
    project_defs: &[MechanicDef],
) -> BTreeSet<String> {
    let mut paths = BTreeSet::new();
    let scene_dir = project_root.join(scene_dir_rel);

    for def in project_defs {
        if let MechanicScriptSource::File(relative) = &def.script {
            if project_root.join(relative).is_file() {
                paths.insert(relative.clone());
            }
        }
    }

    for def in &scene.mechanics {
        if let MechanicScriptSource::File(relative) = &def.script {
            if scene_dir.join(relative).is_file() {
                paths.insert(format!("{scene_dir_rel}/{relative}"));
            } else if project_root.join(relative).is_file() {
                paths.insert(relative.clone());
            }
        }
    }

    paths
}

fn validate_mechanic_def_source(
    def: &MechanicDef,
    scene_dir: Option<&Path>,
    project_root: &Path,
    copied_files: &HashSet<PathBuf>,
    packaged: Option<&PackagedPaths<'_>>,
    context: &str,
) -> Result<(), ExportError> {
    let source = match &def.script {
        MechanicScriptSource::Inline(source) => source.clone(),
        MechanicScriptSource::File(relative) => {
            let script_path = resolve_mechanic_script_path(scene_dir, project_root, relative);
            require_file(&script_path, context)?;
            if !copied_files.contains(&script_path) {
                return Err(ExportError(format!(
                    "{context}: mechanic script {} must live inside mechanics/, scripts/, scenes/, or the default assets/ directory to be included in exported bundles",
                    script_path.display()
                )));
            }
            if let Some(paths) = packaged {
                paths.require_exact_path(&script_path, context)?;
            }
            at(&script_path, fs::read_to_string(&script_path))?
        }
    };

    let report = validate_mechanic_source(&source, def.scope, &def.params);
    if !report.valid {
        let messages: Vec<_> = report
            .issues
            .iter()
            .filter(|issue| issue.severity == nova_scripting::ValidationSeverity::Error)
            .map(|issue| issue.message.as_str())
            .collect();
        return Err(ExportError(format!(
            "{context}: invalid mechanic script: {}",
            messages.join("; ")
        )));
    }
    Ok(())
}

fn resolve_mechanic_script_path(
    scene_dir: Option<&Path>,
    project_root: &Path,
    relative: &str,
) -> PathBuf {
    if let Some(scene_dir) = scene_dir {
        let candidate = scene_dir.join(relative);
        if candidate.is_file() {
            return candidate;
        }
    }
    project_root.join(relative)
}
