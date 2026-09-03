mod convert;
mod nud;
mod nut;
mod omo;
mod reader;
mod vbn;

use anyhow::Result;
use log::info;
use ssbh_wgpu::ModelFolder;
use std::path::Path;

pub use convert::convert_folder;

pub fn is_pokken_filename(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "nud" | "vbn" | "nut" | "omo"
            )
        })
}

pub fn folder_has_pokken_files(folder: &Path) -> bool {
    std::fs::read_dir(folder)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| {
            entry
                .path()
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|ext| {
                    matches!(
                        ext.to_ascii_lowercase().as_str(),
                        "nud" | "vbn" | "nut" | "omo"
                    )
                })
        })
}

pub fn try_load_pokken(folder: &Path, model: &mut ModelFolder) -> Result<()> {
    if !folder_has_pokken_files(folder) {
        return Ok(());
    }

    let converted = convert_folder(folder)?;
    let mut loaded = 0;

    if model.meshes.is_empty() {
        if let Some((name, mesh)) = converted.mesh {
            model.meshes.push((name, Some(mesh)));
            loaded += 1;
        }
    }
    // Animation-only folders still need the nearby VBN to name OMO tracks, but injecting
    // that skeleton draws a second rest-pose armature next to the character.
    let has_mesh = !model.meshes.is_empty();
    if has_mesh && model.skels.is_empty() {
        if let Some((name, skel)) = converted.skel {
            model.skels.push((name, Some(skel)));
            loaded += 1;
        }
    }
    if has_mesh && model.matls.is_empty() {
        if let Some((name, matl)) = converted.matl {
            model.matls.push((name, Some(matl)));
            loaded += 1;
        }
    }
    if has_mesh && model.modls.is_empty() {
        if let Some((name, modl)) = converted.modl {
            model.modls.push((name, Some(modl)));
            loaded += 1;
        }
    }
    if model.nutexbs.is_empty() && !converted.nutexbs.is_empty() {
        loaded += converted.nutexbs.len();
        model.nutexbs.extend(
            converted
                .nutexbs
                .into_iter()
                .map(|(name, nutexb)| (name, Some(nutexb))),
        );
    }
    if !converted.anims.is_empty() {
        loaded += converted.anims.len();
        model.anims.extend(
            converted
                .anims
                .into_iter()
                .map(|(name, anim)| (name, Some(anim))),
        );
    }

    if loaded > 0 {
        info!(
            "Loaded Pokken Tournament files from {} as Smash Ultimate preview data",
            folder.display()
        );
    }
    Ok(())
}

pub fn load_model_folder(folder: impl AsRef<Path>) -> ModelFolder {
    let folder = folder.as_ref();
    let mut model = ModelFolder::load_folder(folder);
    if let Err(e) = try_load_pokken(folder, &mut model) {
        log::error!("Failed to load Pokken files in {}: {e}", folder.display());
    }
    model
}
