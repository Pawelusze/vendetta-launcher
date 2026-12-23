use std::collections::HashMap;
use std::fs;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{ContentRecord, Instance, InstanceStore, files};
use crate::error::{Error, Result};
use crate::paths::safe_relative;

const MAX_IMPORT_BYTES: u64 = 512 * 1024 * 1024;
const MAX_IMPORT_NAME: usize = 128;
const ZIP_BUFFER: usize = 64 * 1024;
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

impl InstanceStore {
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
                if !is_content_file(&entry, &name, kind) {
                    continue;
                }
                items.push(content_item(&records, kind, &name));
            }
        }
        items.sort_by_cached_key(|item| item.title.to_lowercase());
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
        files::trash(&self.existing_content(id, file)?)?;
        self.update(id, |instance| {
            instance.content.retain(|record| record.file != file);
        })
    }

    pub fn stage_remove_content(
        &self,
        id: &str,
        file: &str,
    ) -> Result<(Instance, Option<ContentRecord>, files::UndoTicket)> {
        let existing_path = self.existing_content(id, file)?;
        let record = self.get(id)?.content.into_iter().find(|r| r.file == file);
        let ticket = files::stage_trash(self.paths.root(), &existing_path)?;
        let updated = self.update(id, |instance| {
            instance.content.retain(|r| r.file != file);
        })?;
        Ok((updated, record, ticket))
    }

    pub fn restore_content(
        &self,
        id: &str,
        record: Option<ContentRecord>,
        ticket: &files::UndoTicket,
    ) -> Result<Instance> {
        files::restore_trash(ticket)?;
        if let Some(rec) = record {
            self.update(id, |instance| {
                instance.content.retain(|r| r.file != rec.file);
                instance.content.push(rec);
            })
        } else {
            self.get(id)
        }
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
        let relative = safe_relative(file)?;
        if ContentKind::from_path(file).is_none() {
            return Err(Error::UnsafePack(file.to_owned()));
        }
        Ok(self.paths.game(id).join(relative))
    }
}

fn is_content_file(entry: &fs::DirEntry, name: &str, kind: ContentKind) -> bool {
    let name = name.strip_suffix(DISABLED_SUFFIX).unwrap_or(name);
    match kind {
        ContentKind::Mod => files::has_extension(name, "jar"),
        ContentKind::Resourcepack | ContentKind::Shader => {
            !name.starts_with('.')
                && (files::has_extension(name, "zip")
                    || entry.file_type().is_ok_and(|t| t.is_dir()))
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

fn with_disabled_suffix(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(DISABLED_SUFFIX);
    name.into()
}

pub fn import_kind(source: &Path, modded: bool) -> Option<ContentKind> {
    let meta = fs::symlink_metadata(source).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_IMPORT_BYTES {
        return None;
    }
    let name = source.file_name()?.to_str()?;
    if name.starts_with('.') || name.len() > MAX_IMPORT_NAME || name.contains(['/', '\\', ':']) {
        return None;
    }
    let extension = Path::new(name).extension()?.to_str()?.to_ascii_lowercase();
    match extension.as_str() {
        "jar" if modded => Some(ContentKind::Mod),
        "zip" => {
            let file = fs::File::open(source).ok()?;
            let archive = zip::ZipArchive::new(BufReader::with_capacity(ZIP_BUFFER, file)).ok()?;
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
    fn content_kind_comes_from_top_folder() {
        assert_eq!(ContentKind::from_path("mods/a.jar"), Some(ContentKind::Mod));
        assert_eq!(ContentKind::from_path("config/a.toml"), None);
    }
}
