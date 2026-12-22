use std::collections::HashMap;
use std::fs;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::core::error::{Error, Result};
use crate::core::game::loader::Loader;
use crate::core::paths::Paths;
use crate::core::settings::MEMORY_RANGE_MB;
use crate::core::store;

const MAX_NAME_CHARS: usize = 48;
const MAX_NOTES_CHARS: usize = 20_000;
const MAX_HOOK_CHARS: usize = 2_000;
const MAX_IMPORT_BYTES: u64 = 512 * 1024 * 1024;
const DISABLED_SUFFIX: &str = ".disabled";

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ContentKind {
    Mod,
    Resourcepack,
    Shader,
}

impl ContentKind {
    pub const ALL: [Self; 3] = [Self::Mod, Self::Resourcepack, Self::Shader];

    pub fn folder(self) -> &'static str {
        match self {
            Self::Mod => "mods",
            Self::Resourcepack => "resourcepacks",
            Self::Shader => "shaderpacks",
        }
    }

    pub fn from_project_type(kind: &str) -> Option<Self> {
        match kind {
            "mod" => Some(Self::Mod),
            "resourcepack" => Some(Self::Resourcepack),
            "shader" => Some(Self::Shader),
            _ => None,
        }
    }

    pub fn from_path(relative: &str) -> Option<Self> {
        let (folder, _) = relative.split_once('/')?;
        Self::ALL.into_iter().find(|kind| kind.folder() == folder)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContentRecord {
    pub file: String,
    pub kind: ContentKind,
    pub project_id: String,
    pub version_id: String,
    pub title: String,
    pub icon: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackOrigin {
    pub project_id: String,
    pub version_id: String,
    pub version_name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Instance {
    pub id: String,
    pub name: String,
    pub game_version: String,
    pub loader: Option<Loader>,
    #[serde(default)]
    pub memory_override: Option<u32>,
    #[serde(default)]
    pub lwjgl: Option<String>,
    #[serde(default)]
    pub block: Option<String>,
    #[serde(default)]
    pub background: Option<String>,
    pub icon: Option<String>,
    pub pack: Option<PackOrigin>,
    pub created_at: u64,
    pub last_played: Option<u64>,
    #[serde(default)]
    pub installing: bool,
    #[serde(default)]
    pub content: Vec<ContentRecord>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub hooks: Hooks,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Hooks {
    pub pre_launch: String,
    pub post_exit: String,
    pub wrapper: String,
}

pub struct NewInstance {
    pub name: String,
    pub game_version: String,
    pub loader: Option<Loader>,
    pub memory_override: Option<u32>,
    pub icon: Option<String>,
    pub pack: Option<PackOrigin>,
    pub installing: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContentItem {
    pub file: String,
    pub kind: ContentKind,
    pub title: String,
    pub icon: Option<String>,
    pub project_id: Option<String>,
    pub enabled: bool,
}

pub struct InstanceStore {
    paths: Paths,
    items: Mutex<Vec<Instance>>,
}

impl InstanceStore {
    pub fn load(paths: Paths) -> Result<Self> {
        fs::create_dir_all(paths.instances())?;
        let mut items = Vec::new();
        for entry in fs::read_dir(paths.instances())?.flatten() {
            let Ok(bytes) = fs::read(entry.path().join("instance.json")) else {
                continue;
            };
            match serde_json::from_slice::<Instance>(&bytes) {
                Ok(instance) if instance.installing => {
                    let _ = fs::remove_dir_all(entry.path());
                }
                Ok(instance) => items.push(instance),
                Err(_) => {}
            }
        }
        items.sort_by_key(|instance: &Instance| std::cmp::Reverse(instance.created_at));
        Ok(Self {
            paths,
            items: Mutex::new(items),
        })
    }

    pub fn list(&self) -> Vec<Instance> {
        self.items
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }

    pub fn get(&self, id: &str) -> Result<Instance> {
        self.items
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .iter()
            .find(|instance| instance.id == id)
            .cloned()
            .ok_or_else(|| Error::UnknownInstance(id.to_owned()))
    }

    pub fn create(&self, new: NewInstance) -> Result<Instance> {
        let mut raw = [0; 8];
        getrandom::fill(&mut raw).map_err(|error| std::io::Error::other(error.to_string()))?;
        let instance = Instance {
            id: hex::encode(raw),
            name: clean_name(&new.name).unwrap_or_else(|| new.game_version.clone()),
            game_version: new.game_version,
            loader: new.loader,
            memory_override: new.memory_override,
            lwjgl: None,
            block: None,
            background: None,
            icon: new.icon,
            pack: new.pack,
            created_at: now_ms(),
            last_played: None,
            installing: new.installing,
            content: Vec::new(),
            notes: String::new(),
            hooks: Hooks::default(),
        };
        fs::create_dir_all(self.paths.game(&instance.id))?;
        store::write(&self.paths.instance_file(&instance.id), &instance)?;
        self.items
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .insert(0, instance.clone());
        Ok(instance)
    }

    pub fn update(&self, id: &str, change: impl FnOnce(&mut Instance)) -> Result<Instance> {
        let (snapshot, changed) = {
            let mut items = self
                .items
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            let instance = items
                .iter_mut()
                .find(|instance| instance.id == id)
                .ok_or_else(|| Error::UnknownInstance(id.to_owned()))?;
            let before = instance.clone();
            change(instance);
            let changed = *instance != before;
            (instance.clone(), changed)
        };
        if changed {
            store::write(&self.paths.instance_file(id), &snapshot)?;
        }
        Ok(snapshot)
    }

    pub fn rename(&self, id: &str, name: &str) -> Result<Instance> {
        let name = clean_name(name);
        self.update(id, |instance| {
            if let Some(name) = name {
                instance.name = name;
            }
        })
    }

    pub fn set_memory(&self, id: &str, megabytes: Option<u32>) -> Result<Instance> {
        let (minimum, maximum) = MEMORY_RANGE_MB;
        self.update(id, |instance| {
            instance.memory_override = megabytes.map(|value| value.clamp(minimum, maximum));
        })
    }

    pub fn set_look(
        &self,
        id: &str,
        block: Option<String>,
        background: Option<String>,
    ) -> Result<Instance> {
        self.update(id, |instance| {
            instance.block = block;
            instance.background = background;
        })
    }

    pub fn set_notes(&self, id: &str, notes: &str) -> Result<Instance> {
        let notes: String = notes.chars().take(MAX_NOTES_CHARS).collect();
        self.update(id, |instance| instance.notes = notes)
    }

    pub fn set_hooks(&self, id: &str, hooks: Hooks) -> Result<Instance> {
        let clip = |text: &str| text.trim().chars().take(MAX_HOOK_CHARS).collect::<String>();
        let hooks = Hooks {
            pre_launch: clip(&hooks.pre_launch),
            post_exit: clip(&hooks.post_exit),
            wrapper: clip(&hooks.wrapper),
        };
        self.update(id, |instance| instance.hooks = hooks)
    }

    pub fn mark_played(&self, id: &str) -> Result<Instance> {
        self.update(id, |instance| instance.last_played = Some(now_ms()))
    }

    pub fn move_to_trash(&self, id: &str) -> Result<()> {
        self.get(id)?;
        let directory = self.paths.instance_dir(id);
        if directory.exists() {
            trash_path(&directory)?;
        }
        self.items
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .retain(|instance| instance.id != id);
        Ok(())
    }

    pub fn remove_sync(&self, id: &str) -> Result<()> {
        self.items
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .retain(|instance| instance.id != id);
        match fs::remove_dir_all(self.paths.instance_dir(id)) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
            _ => Ok(()),
        }
    }

    pub async fn remove(&self, id: &str) -> Result<()> {
        self.items
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .retain(|instance| instance.id != id);
        let directory = self.paths.instance_dir(id);
        tokio::task::spawn_blocking(move || match fs::remove_dir_all(directory) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
            _ => Ok(()),
        })
        .await?
    }

    pub fn content(&self, id: &str) -> Result<Vec<ContentItem>> {
        let instance = self.get(id)?;
        let records: HashMap<&str, &ContentRecord> = instance
            .content
            .iter()
            .map(|record| (record.file.as_str(), record))
            .collect();
        let game = self.paths.game(id);
        let mut items = Vec::new();
        for kind in ContentKind::ALL {
            let Ok(entries) = fs::read_dir(game.join(kind.folder())) else {
                continue;
            };
            for entry in entries.flatten() {
                let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                    continue;
                };
                if !is_content_file(&entry.path(), &name, kind) {
                    continue;
                }
                items.push(content_item(&records, kind, &name));
            }
        }
        items.sort_by_key(|item| item.title.to_lowercase());
        Ok(items)
    }

    pub fn import_files(&self, id: &str, sources: &[PathBuf]) -> Result<usize> {
        let instance = self.get(id)?;
        let game = self.paths.game(id);
        let mut imported = 0;
        for source in sources {
            let Some(kind) = import_kind(source, instance.loader.is_some()) else {
                continue;
            };
            let Some(name) = source.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let folder = game.join(kind.folder());
            fs::create_dir_all(&folder)?;
            let target = folder.join(name);
            let part = folder.join(format!(".{name}.part"));
            fs::copy(source, &part)?;
            fs::rename(&part, &target)?;
            imported += 1;
        }
        Ok(imported)
    }

    pub fn set_content_enabled(&self, id: &str, file: &str, enabled: bool) -> Result<()> {
        let active = self.content_path(id, file)?;
        let disabled = with_disabled_suffix(&active);
        let (from, to) = if enabled {
            (disabled, active)
        } else {
            (active, disabled)
        };
        fs::rename(from, to)?;
        Ok(())
    }

    pub fn remove_content(&self, id: &str, file: &str) -> Result<Instance> {
        let active = self.content_path(id, file)?;
        let target = if active.exists() {
            active
        } else {
            with_disabled_suffix(&active)
        };
        trash_path(&target)?;
        self.update(id, |instance| {
            instance.content.retain(|record| record.file != file);
        })
    }

    pub fn existing_content(&self, id: &str, file: &str) -> Result<PathBuf> {
        let active = self.content_path(id, file)?;
        if active.exists() {
            Ok(active)
        } else {
            Ok(with_disabled_suffix(&active))
        }
    }

    fn content_path(&self, id: &str, file: &str) -> Result<PathBuf> {
        let relative = crate::core::modrinth::safe_relative(file)?;
        if ContentKind::from_path(file).is_none() {
            return Err(Error::UnsafePack(file.to_owned()));
        }
        Ok(self.paths.game(id).join(relative))
    }
}

fn is_content_file(path: &Path, name: &str, kind: ContentKind) -> bool {
    let name = name.strip_suffix(DISABLED_SUFFIX).unwrap_or(name);
    match kind {
        ContentKind::Mod => name.ends_with(".jar"),
        ContentKind::Resourcepack | ContentKind::Shader => {
            !name.starts_with('.') && (name.ends_with(".zip") || path.is_dir())
        }
    }
}

fn content_item(
    records: &HashMap<&str, &ContentRecord>,
    kind: ContentKind,
    name: &str,
) -> ContentItem {
    let bare = name.strip_suffix(DISABLED_SUFFIX).unwrap_or(name);
    let file = format!("{}/{bare}", kind.folder());
    let record = records.get(file.as_str()).copied();
    ContentItem {
        title: record.map_or_else(|| bare.to_owned(), |record| record.title.clone()),
        icon: record.and_then(|record| record.icon.clone()),
        project_id: record.map(|record| record.project_id.clone()),
        enabled: bare == name,
        kind,
        file,
    }
}

pub fn trash_path(path: &Path) -> Result<()> {
    let mut context = trash::TrashContext::default();
    #[cfg(target_os = "macos")]
    {
        use trash::macos::{DeleteMethod, TrashContextExtMacos};
        context.set_delete_method(DeleteMethod::NsFileManager);
    }
    context
        .delete(path)
        .map_err(|error| std::io::Error::other(error.to_string()).into())
}

fn with_disabled_suffix(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(DISABLED_SUFFIX);
    name.into()
}

fn clean_name(name: &str) -> Option<String> {
    let cleaned: String = name.trim().chars().take(MAX_NAME_CHARS).collect();
    (!cleaned.is_empty()).then_some(cleaned)
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}

pub fn import_kind(source: &Path, modded: bool) -> Option<ContentKind> {
    let meta = fs::symlink_metadata(source).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_IMPORT_BYTES {
        return None;
    }
    let name = source.file_name()?.to_str()?;
    if name.starts_with('.') || name.len() > 128 || name.contains(['/', '\\', ':']) {
        return None;
    }
    let extension = Path::new(name).extension()?.to_str()?.to_ascii_lowercase();
    match extension.as_str() {
        "jar" if modded => Some(ContentKind::Mod),
        "zip" => {
            let file = fs::File::open(source).ok()?;
            let archive = zip::ZipArchive::new(BufReader::new(file)).ok()?;
            let mut has_pack = false;
            for entry in archive.file_names().flatten() {
                if entry.starts_with("shaders/") {
                    return Some(ContentKind::Shader);
                }
                if entry == "pack.mcmeta" {
                    has_pack = true;
                }
            }
            has_pack.then_some(ContentKind::Resourcepack)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_trimmed_and_capped() {
        assert_eq!(clean_name("  Survival  ").as_deref(), Some("Survival"));
        assert_eq!(clean_name("   "), None);
        assert_eq!(clean_name(&"x".repeat(80)).unwrap().chars().count(), 48);
    }

    #[test]
    fn content_kind_comes_from_top_folder() {
        assert_eq!(ContentKind::from_path("mods/a.jar"), Some(ContentKind::Mod));
        assert_eq!(ContentKind::from_path("config/a.toml"), None);
    }
}
