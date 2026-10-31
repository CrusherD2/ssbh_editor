use serde::Deserialize;
use ssbh_wgpu::ModelFolder;
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Default)]
pub struct ModConfig {
    pub share_to_vanilla: HashMap<String, Vec<String>>,
    pub share_to_added: HashMap<String, Vec<String>>,
    pub new_dir_infos_base: HashMap<String, String>,
}

#[derive(Deserialize)]
struct ConfigJson {
    #[serde(default)]
    #[serde(rename = "share-to-vanilla")]
    share_to_vanilla: HashMap<String, Vec<String>>,
    #[serde(default)]
    #[serde(rename = "share-to-added")]
    share_to_added: HashMap<String, Vec<String>>,
    #[serde(default)]
    #[serde(rename = "new-dir-infos-base")]
    new_dir_infos_base: HashMap<String, String>,
}

pub struct SlotFileResolver {
    pub slot_folder: PathBuf,
    shared_sources: HashMap<String, PathBuf>,
}

impl SlotFileResolver {
    pub fn new(mod_root: &Path, slot_folder: &Path, config: &ModConfig) -> Option<Self> {
        let slot_path = mod_relative_path(mod_root, slot_folder)?;
        let shared_sources = collect_shared_sources(mod_root, config, &slot_path);
        Some(Self {
            slot_folder: slot_folder.to_path_buf(),
            shared_sources,
        })
    }

    pub fn resolve_file(&self, file_name: &str) -> Option<PathBuf> {
        let local = self.slot_folder.join(file_name);
        if local.is_file() {
            return Some(local);
        }
        self.shared_sources.get(file_name).cloned()
    }

    pub fn effective_file_names(&self) -> HashSet<String> {
        let mut names = local_file_names(&self.slot_folder);
        names.extend(self.shared_sources.keys().cloned());
        names
    }
}

pub fn find_mod_root(folder_path: &Path) -> Option<PathBuf> {
    let mut current = folder_path.to_path_buf();
    for _ in 0..12 {
        if current.join("config.json").is_file() {
            return Some(current);
        }
        current = current.parent()?.to_path_buf();
    }
    None
}

pub fn load_mod_config(mod_root: &Path) -> Option<ModConfig> {
    let text = std::fs::read_to_string(mod_root.join("config.json")).ok()?;
    let config: ConfigJson = serde_json::from_str(&text).ok()?;
    Some(ModConfig {
        share_to_vanilla: config
            .share_to_vanilla
            .into_iter()
            .map(|(k, v)| {
                (
                    normalize_game_path(&k),
                    v.into_iter().map(|p| normalize_game_path(&p)).collect(),
                )
            })
            .collect(),
        share_to_added: config
            .share_to_added
            .into_iter()
            .map(|(k, v)| {
                (
                    normalize_game_path(&k),
                    v.into_iter().map(|p| normalize_game_path(&p)).collect(),
                )
            })
            .collect(),
        new_dir_infos_base: config
            .new_dir_infos_base
            .into_iter()
            .map(|(k, v)| (normalize_game_path(&k), normalize_game_path(&v)))
            .collect(),
    })
}

pub fn mod_relative_path(mod_root: &Path, path: &Path) -> Option<String> {
    let mod_root = normalize_path(mod_root);
    let path = normalize_path(path);
    let relative = path.strip_prefix(&mod_root).ok()?;
    Some(normalize_game_path(&relative.to_string_lossy()))
}

pub fn effective_file_names(
    folder_path: &Path,
    mod_root: Option<&Path>,
    config: Option<&ModConfig>,
) -> HashSet<String> {
    if let (Some(mod_root), Some(config)) = (mod_root, config) {
        if let Some(resolver) = SlotFileResolver::new(mod_root, folder_path, config) {
            return resolver.effective_file_names();
        }
    }

    local_file_names(folder_path)
}

pub fn load_model_folder_with_config(
    folder: &Path,
    resolver: Option<&SlotFileResolver>,
) -> ModelFolder {
    let mut model = ModelFolder::load_folder(folder);
    if let Some(resolver) = resolver {
        overlay_shared_files(&mut model, resolver);
    }
    model
}

fn overlay_shared_files(model: &mut ModelFolder, resolver: &SlotFileResolver) {
    let mut loaded_folders: HashMap<PathBuf, ModelFolder> = HashMap::new();

    for file_name in resolver.effective_file_names() {
        if resolver.slot_folder.join(&file_name).is_file() {
            continue;
        }

        let Some(source_path) = resolver.shared_sources.get(&file_name) else {
            continue;
        };

        let Some(parent) = source_path.parent() else {
            continue;
        };

        let source_model = loaded_folders
            .entry(parent.to_path_buf())
            .or_insert_with(|| ModelFolder::load_folder(parent));
        copy_model_file(model, source_model, &file_name);
    }
}

fn collect_shared_sources(
    mod_root: &Path,
    config: &ModConfig,
    slot_path: &str,
) -> HashMap<String, PathBuf> {
    let mut sources = HashMap::new();
    let slot_prefix = format!("{slot_path}/");

    for share_map in [&config.share_to_vanilla, &config.share_to_added] {
        for (source_path, targets) in share_map {
            for target in targets {
                if target != slot_path && !target.starts_with(&slot_prefix) {
                    continue;
                }

                let Some(file_name) = Path::new(target).file_name().and_then(|name| name.to_str())
                else {
                    continue;
                };

                let source = game_path_to_fs(mod_root, source_path);
                if source.is_file() {
                    sources.insert(file_name.to_string(), source);
                }
            }
        }
    }

    if let Some(share_base) = config.new_dir_infos_base.get(slot_path) {
        add_files_from_shared_dir(mod_root, share_base, &mut sources);
    }

    for (slot_subdir, share_base) in &config.new_dir_infos_base {
        if slot_path == slot_subdir {
            add_files_from_shared_dir(mod_root, share_base, &mut sources);
        } else if let Some(suffix) = slot_path.strip_prefix(&format!("{slot_subdir}/")) {
            let share_path = format!("{share_base}/{suffix}");
            add_files_from_shared_dir(mod_root, &share_path, &mut sources);
        }
    }

    sources
}

fn add_files_from_shared_dir(
    mod_root: &Path,
    share_path: &str,
    sources: &mut HashMap<String, PathBuf>,
) {
    let share_dir = game_path_to_fs(mod_root, share_path);
    if !share_dir.is_dir() {
        return;
    }

    let Ok(entries) = std::fs::read_dir(&share_dir) else {
        return;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        sources.entry(file_name.to_string()).or_insert(path);
    }
}

fn local_file_names(folder: &Path) -> HashSet<String> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return HashSet::new();
    };

    entries
        .flatten()
        .filter_map(|entry| {
            if !entry.path().is_file() {
                return None;
            }
            entry.file_name().to_str().map(str::to_string)
        })
        .collect()
}

fn game_path_to_fs(mod_root: &Path, game_path: &str) -> PathBuf {
    let relative = normalize_game_path(game_path);
    relative
        .split('/')
        .fold(mod_root.to_path_buf(), |path, part| path.join(part))
}

fn normalize_game_path(path: &str) -> String {
    path.replace('\\', "/")
}

fn normalize_path(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            Component::Normal(part) => normalized.push(part),
        }
    }
    normalized
}

fn copy_model_file(merged: &mut ModelFolder, source: &ModelFolder, file_name: &str) {
    macro_rules! try_copy {
        ($field:ident) => {
            if let Some(entry) = source.$field.iter().find(|(name, _)| name == file_name) {
                if let Some(index) = merged.$field.iter().position(|(name, _)| name == file_name) {
                    merged.$field[index] = (entry.0.clone(), entry.1.clone());
                } else {
                    merged.$field.push((entry.0.clone(), entry.1.clone()));
                }
                return;
            }
        };
    }

    try_copy!(meshes);
    try_copy!(meshexes);
    try_copy!(skels);
    try_copy!(matls);
    try_copy!(modls);
    try_copy!(anims);
    try_copy!(adjs);
    try_copy!(hlpbs);
    try_copy!(nutexbs);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn mod_relative_path_uses_forward_slashes() {
        let temp = std::env::temp_dir().join("ssbh_editor_mod_config_test");
        let _ = fs::remove_dir_all(&temp);
        fs::create_dir_all(&temp).unwrap();

        let mod_root = temp.join("MyMod");
        let slot = mod_root
            .join("fighter")
            .join("mario")
            .join("model")
            .join("body")
            .join("c02");
        fs::create_dir_all(&slot).unwrap();

        assert_eq!(
            mod_relative_path(&mod_root, &slot),
            Some("fighter/mario/model/body/c02".to_owned())
        );

        let _ = fs::remove_dir_all(&temp);
    }

    #[test]
    fn shared_sources_reverse_lookup() {
        let temp = std::env::temp_dir().join("ssbh_editor_mod_config_share_test");
        let _ = fs::remove_dir_all(&temp);
        fs::create_dir_all(&temp).unwrap();

        let mod_root = temp.clone();
        let c00 = mod_root
            .join("fighter")
            .join("mario")
            .join("model")
            .join("body")
            .join("c00");
        let c02 = mod_root
            .join("fighter")
            .join("mario")
            .join("model")
            .join("body")
            .join("c02");
        fs::create_dir_all(&c00).unwrap();
        fs::create_dir_all(&c02).unwrap();
        fs::write(c00.join("model.numdlb"), b"base-model").unwrap();
        fs::write(c02.join("texture.nutexb"), b"alt-texture").unwrap();

        let config = ModConfig {
            share_to_vanilla: HashMap::from([(
                "fighter/mario/model/body/c00/model.numdlb".to_owned(),
                vec!["fighter/mario/model/body/c02/model.numdlb".to_owned()],
            )]),
            ..Default::default()
        };

        let resolver = SlotFileResolver::new(&mod_root, &c02, &config).unwrap();
        let names: HashSet<_> = resolver.effective_file_names();
        assert!(names.contains("texture.nutexb"));
        assert!(names.contains("model.numdlb"));
        assert_eq!(
            resolver.resolve_file("model.numdlb"),
            Some(c00.join("model.numdlb"))
        );

        let _ = fs::remove_dir_all(&temp);
    }
}
