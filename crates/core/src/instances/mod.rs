pub mod content;
pub mod files;
pub mod library;

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, RwLock};

use serde::{Deserialize, Serialize};

pub use content::{ContentItem, ContentKind};

use crate::clock::now_ms;
use crate::error::{Error, Result};
use crate::game::loader::Loader;
use crate::paths::Paths;
use crate::persist;
use crate::settings::MEMORY_RANGE_MB;

const MAX_NAME_CHARS: usize = 48;
const MAX_NOTES_CHARS: usize = 20_000;
const MAX_HOOK_CHARS: usize = 2_000;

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

#[derive(Default)]
pub struct NewInstance {
    pub name: String,
    pub game_version: String,
    pub loader: Option<Loader>,
    pub memory_override: Option<u32>,
    pub icon: Option<String>,
    pub pack: Option<PackOrigin>,
    pub installing: bool,
}

impl NewInstance {
    pub fn like(source: &Instance, name: String) -> Self {
        Self {
            name,
            game_version: source.game_version.clone(),
            loader: source.loader.clone(),
            memory_override: source.memory_override,
            icon: source.icon.clone(),
            pack: source.pack.clone(),
            installing: false,
        }
    }
}

pub struct InstanceStore {
    paths: Paths,
    items: RwLock<Vec<Instance>>,
    // Serializes disk writes so readers never block on filesystem I/O.
    write: Mutex<()>,
}

impl InstanceStore {
    pub fn load(paths: Paths) -> Result<(Self, Vec<PathBuf>)> {
        fs::create_dir_all(paths.instances())?;
        let mut items = Vec::new();
        let mut stale = Vec::new();
        for entry in fs::read_dir(paths.instances())?.flatten() {
            let Ok(bytes) = fs::read(entry.path().join("instance.json")) else {
                continue;
            };
            match serde_json::from_slice::<Instance>(&bytes) {
                Ok(instance) if instance.installing => stale.push(entry.path()),
                Ok(instance) => items.push(instance),
                Err(_) => {}
            }
        }
        items.sort_by_key(|instance: &Instance| std::cmp::Reverse(instance.created_at));
        Ok((
            Self {
                paths,
                items: RwLock::new(items),
                write: Mutex::new(()),
            },
            stale,
        ))
    }

    pub fn list(&self) -> Vec<Instance> {
        self.items.read().expect("instances lock").clone()
    }

    pub fn get(&self, id: &str) -> Result<Instance> {
        self.items
            .read()
            .expect("instances lock")
            .iter()
            .find(|instance| instance.id == id)
            .cloned()
            .ok_or_else(|| Error::UnknownInstance(id.to_owned()))
    }

    pub fn create(&self, new: NewInstance) -> Result<Instance> {
        let mut raw = [0; 8];
        getrandom::fill(&mut raw)?;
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
        let _writing = self.write.lock().expect("instances write lock");
        fs::create_dir_all(self.paths.game(&instance.id))?;
        persist::save(&self.paths.instance_file(&instance.id), &instance)?;
        self.items
            .write()
            .expect("instances lock")
            .insert(0, instance.clone());
        Ok(instance)
    }

    pub fn update(&self, id: &str, change: impl FnOnce(&mut Instance)) -> Result<Instance> {
        let _writing = self.write.lock().expect("instances write lock");
        let current = self.get(id)?;
        let mut next = current.clone();
        change(&mut next);
        if next != current {
            persist::save(&self.paths.instance_file(id), &next)?;
            let mut items = self.items.write().expect("instances lock");
            if let Some(slot) = items.iter_mut().find(|instance| instance.id == id) {
                slot.clone_from(&next);
            }
        }
        Ok(next)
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

    pub fn set_hooks(&self, id: &str, hooks: &Hooks) -> Result<Instance> {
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
            files::trash(&directory)?;
        }
        self.forget(id);
        Ok(())
    }

    pub fn stage_delete(&self, id: &str) -> Result<(Instance, files::UndoTicket)> {
        let instance = self.get(id)?;
        let directory = self.paths.instance_dir(id);
        let ticket = files::stage_trash(self.paths.root(), &directory)?;
        self.forget(id);
        Ok((instance, ticket))
    }

    pub fn restore_deleted(
        &self,
        instance: Instance,
        ticket: &files::UndoTicket,
    ) -> Result<Instance> {
        files::restore_trash(ticket)?;
        let mut guard = self.items.write().expect("instances lock");
        guard.retain(|existing| existing.id != instance.id);
        guard.insert(0, instance.clone());
        Ok(instance)
    }

    pub async fn remove(&self, id: &str) -> Result<()> {
        self.forget(id);
        let directory = self.paths.instance_dir(id);
        tokio::task::spawn_blocking(move || remove_directory(&directory)).await?
    }

    pub fn discard(&self, id: &str) -> Result<()> {
        self.forget(id);
        remove_directory(&self.paths.instance_dir(id))
    }

    fn forget(&self, id: &str) {
        self.items
            .write()
            .expect("instances lock")
            .retain(|instance| instance.id != id);
    }
}

fn remove_directory(directory: &Path) -> Result<()> {
    match fs::remove_dir_all(directory) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

fn clean_name(name: &str) -> Option<String> {
    let cleaned: String = name.trim().chars().take(MAX_NAME_CHARS).collect();
    (!cleaned.is_empty()).then_some(cleaned)
}
