use std::collections::{HashMap, HashSet};
use std::fs::{self, DirEntry, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use reqwest::Client;
use serde::Serialize;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use super::{ContentKind, Instance, InstanceStore, NewInstance, files};
use crate::clock::epoch_ms;
use crate::error::{Error, Result};
use crate::game::loader::valid_version;
use crate::modrinth::pack::{self, PackFile, PackIndex};
use crate::modrinth::{self, ProjectVersion, safe_relative};
use crate::paths::Paths;

const ZIP_BUFFER: usize = 64 * 1024;

pub const MANIFEST: &str = "instance.json";
const GAME_ROOT: &str = "game/";
const SKIPPED: [&str; 6] = [
    "logs",
    "crash-reports",
    "screenshots",
    "natives",
    ".cache",
    ".fabric",
];
const MAX_ENTRY_BYTES: u64 = 4 * 1024 * 1024 * 1024;
const MAX_MANIFEST_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct World {
    pub folder: String,
    pub modified: u64,
    pub icon: Option<PathBuf>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Screenshot {
    pub name: String,
    pub path: PathBuf,
    pub modified: u64,
}

pub fn worlds(paths: &Paths, id: &str) -> Vec<World> {
    let Ok(entries) = fs::read_dir(paths.game(id).join("saves")) else {
        return Vec::new();
    };
    let mut worlds: Vec<World> = entries
        .flatten()
        .filter_map(|entry| {
            let dir = entry.path();
            let meta = fs::metadata(dir.join("level.dat")).ok()?;
            if !meta.is_file() {
                return None;
            }
            let folder = entry.file_name().to_str()?.to_owned();
            let icon = dir.join("icon.png");
            Some(World {
                modified: meta.modified().map_or(0, epoch_ms),
                icon: icon.is_file().then_some(icon),
                folder,
            })
        })
        .collect();
    worlds.sort_by_key(|world| std::cmp::Reverse(world.modified));
    worlds
}

pub fn screenshots(paths: &Paths, id: &str) -> Vec<Screenshot> {
    let Ok(entries) = fs::read_dir(paths.game(id).join("screenshots")) else {
        return Vec::new();
    };
    let mut shots: Vec<Screenshot> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_str()?.to_owned();
            if !files::has_extension(&name, "png") {
                return None;
            }
            let modified = entry
                .metadata()
                .and_then(|m| m.modified())
                .map_or(0, epoch_ms);
            Some(Screenshot {
                modified,
                path: entry.path(),
                name,
            })
        })
        .collect();
    shots.sort_by_key(|shot| std::cmp::Reverse(shot.modified));
    shots
}

pub fn game_child(paths: &Paths, id: &str, folder: &str, name: &str) -> Result<PathBuf> {
    let relative = safe_relative(name)?;
    if relative.components().count() != 1 {
        return Err(Error::UnsafePack(name.to_owned()));
    }
    Ok(paths.game(id).join(folder).join(relative))
}

#[derive(Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Part {
    Worlds,
    Servers,
    Mods,
    Textures,
    Shaders,
    Screenshots,
    Settings,
}

fn part_of(name: &str) -> Option<Part> {
    match name {
        "saves" => Some(Part::Worlds),
        "servers.dat" | "servers.dat_old" => Some(Part::Servers),
        "mods" => Some(Part::Mods),
        "resourcepacks" => Some(Part::Textures),
        "shaderpacks" => Some(Part::Shaders),
        "screenshots" => Some(Part::Screenshots),
        "logs" | "crash-reports" | "natives" | ".cache" | ".fabric" => None,
        _ => Some(Part::Settings),
    }
}

fn kind_part(kind: ContentKind) -> Part {
    match kind {
        ContentKind::Mod => Part::Mods,
        ContentKind::Resourcepack => Part::Textures,
        ContentKind::Shader => Part::Shaders,
    }
}

fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        copy_entry(&entry, &to.join(entry.file_name()))?;
    }
    Ok(())
}

fn copy_entry(entry: &DirEntry, target: &Path) -> io::Result<()> {
    let kind = entry.file_type()?;
    if kind.is_dir() {
        copy_tree(&entry.path(), target)?;
    } else if kind.is_file() {
        fs::copy(entry.path(), target)?;
    }
    Ok(())
}

pub fn duplicate(
    paths: &Paths,
    store: &InstanceStore,
    id: &str,
    name: &str,
    parts: &[Part],
) -> Result<Instance> {
    let source = store.get(id)?;
    let copy = store.create(NewInstance::like(&source, name.to_owned()))?;
    let from = paths.game(id);
    let to = paths.game(&copy.id);
    if let Ok(entries) = fs::read_dir(&from) {
        for entry in entries.flatten() {
            let wanted = entry
                .file_name()
                .to_str()
                .and_then(part_of)
                .is_some_and(|part| parts.contains(&part));
            if wanted {
                copy_entry(&entry, &to.join(entry.file_name()))?;
            }
        }
    }
    store.update(&copy.id, move |entry| {
        entry.content = source
            .content
            .into_iter()
            .filter(|record| parts.contains(&kind_part(record.kind)))
            .collect();
        entry.lwjgl = source.lwjgl;
        entry.block = source.block;
        entry.background = source.background;
        entry.notes = source.notes;
        entry.hooks = source.hooks;
    })
}

fn skipped(relative: &Path) -> bool {
    relative
        .components()
        .next()
        .and_then(|first| first.as_os_str().to_str())
        .is_some_and(|first| SKIPPED.contains(&first))
}

fn add_tree<W: Write + io::Seek>(
    writer: &mut ZipWriter<W>,
    root: &Path,
    base: &Path,
    prefix: &str,
    exclude: &dyn Fn(&Path) -> bool,
) -> Result<()> {
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let path = entry.path();
        let relative = path
            .strip_prefix(base)
            .map_err(|_| Error::UnsafePack(path.display().to_string()))?;
        if skipped(relative) || exclude(relative) {
            continue;
        }
        let name = format!("{prefix}{}", relative.to_string_lossy().replace('\\', "/"));
        if entry.file_type()?.is_dir() {
            add_tree(writer, &path, base, prefix, exclude)?;
        } else {
            writer.start_file(name, options)?;
            let mut input = BufReader::with_capacity(ZIP_BUFFER, File::open(&path)?);
            io::copy(&mut input, writer)?;
        }
    }
    Ok(())
}

fn export_path(name: &str, extension: &str) -> Result<PathBuf> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::other("no home folder"))?;
    let clean: String = name
        .chars()
        .map(|character| {
            if character.is_alphanumeric() || character == ' ' || character == '-' {
                character
            } else {
                '_'
            }
        })
        .collect();
    let folder = home.join("Downloads");
    fs::create_dir_all(&folder)?;
    let mut target = folder.join(format!("{}.{extension}", clean.trim()));
    let mut index = 2;
    while target.exists() {
        target = folder.join(format!("{} ({index}).{extension}", clean.trim()));
        index += 1;
    }
    Ok(target)
}

pub fn export_zip(paths: &Paths, store: &InstanceStore, id: &str) -> Result<PathBuf> {
    let instance = store.get(id)?;
    let target = export_path(&instance.name, "zip")?;
    let mut writer = ZipWriter::new(BufWriter::with_capacity(ZIP_BUFFER, File::create(&target)?));
    writer.start_file(MANIFEST, SimpleFileOptions::default())?;
    writer.write_all(&serde_json::to_vec_pretty(&instance)?)?;
    let game = paths.game(id);
    add_tree(&mut writer, &game, &game, GAME_ROOT, &|_| false)?;
    writer.finish()?.flush()?;
    Ok(target)
}

pub async fn export_mrpack(
    http: &Client,
    paths: &Paths,
    store: &InstanceStore,
    id: &str,
) -> Result<PathBuf> {
    let instance = store.get(id)?;
    let ids: Vec<String> = instance
        .content
        .iter()
        .map(|record| record.version_id.clone())
        .collect();
    let versions = modrinth::versions_by_ids(http, &ids).await?;
    let game = paths.game(id);
    tokio::task::spawn_blocking(move || write_mrpack(&instance, &versions, &game)).await?
}

fn write_mrpack(instance: &Instance, versions: &[ProjectVersion], game: &Path) -> Result<PathBuf> {
    let by_version: HashMap<&str, &ProjectVersion> = versions
        .iter()
        .map(|version| (version.id.as_str(), version))
        .collect();
    let mut files = Vec::new();
    let mut packed = HashSet::new();
    for record in &instance.content {
        let Some(file) = by_version
            .get(record.version_id.as_str())
            .and_then(|version| version.primary_file())
        else {
            continue;
        };
        if !game.join(&record.file).is_file() {
            continue;
        }
        files.push(PackFile::new(record.file.clone(), file));
        packed.insert(PathBuf::from(&record.file));
    }
    let index = PackIndex::new(
        instance.name.clone(),
        &instance.game_version,
        instance.loader.as_ref(),
        files,
    );
    let target = export_path(&instance.name, "mrpack")?;
    let mut writer = ZipWriter::new(BufWriter::with_capacity(ZIP_BUFFER, File::create(&target)?));
    writer.start_file(pack::INDEX_NAME, SimpleFileOptions::default())?;
    writer.write_all(&serde_json::to_vec_pretty(&index)?)?;
    let exclude = |relative: &Path| packed.contains(relative) || relative.starts_with("saves");
    add_tree(&mut writer, game, game, pack::OVERRIDES, &exclude)?;
    writer.finish()?.flush()?;
    Ok(target)
}

pub fn import_zip(paths: &Paths, store: &InstanceStore, archive: &Path) -> Result<Instance> {
    let mut zip = ZipArchive::new(BufReader::with_capacity(ZIP_BUFFER, File::open(archive)?))?;
    let mut manifest: Instance = {
        let entry = zip
            .by_name(MANIFEST)
            .map_err(|_| Error::UnsafePack(MANIFEST.to_owned()))?;
        serde_json::from_reader(entry.take(MAX_MANIFEST_BYTES))?
    };
    ensure_valid_versions(&manifest)?;
    manifest.content.retain(|record| {
        safe_relative(&record.file).is_ok() && ContentKind::from_path(&record.file).is_some()
    });
    let created = store.create(NewInstance::like(&manifest, manifest.name.clone()))?;
    if let Err(error) = extract_game(&mut zip, &paths.game(&created.id)) {
        let _ = store.discard(&created.id);
        return Err(error);
    }
    store.update(&created.id, |entry| {
        entry.content = manifest.content;
        entry.lwjgl = manifest.lwjgl;
        entry.block = manifest.block;
        entry.background = manifest.background;
        entry.notes = manifest.notes;
    })
}

fn ensure_valid_versions(manifest: &Instance) -> Result<()> {
    let mut versions = std::iter::once(&manifest.game_version)
        .chain(manifest.loader.iter().map(|loader| &loader.version))
        .chain(manifest.lwjgl.iter());
    match versions.find(|version| !valid_version(version)) {
        Some(invalid) => Err(Error::UnsafePack(invalid.clone())),
        None => Ok(()),
    }
}

fn extract_game(zip: &mut ZipArchive<BufReader<File>>, game: &Path) -> Result<()> {
    let mut created_dirs = HashSet::new();
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index)?;
        let name = entry.name()?.into_owned();
        let Some(relative) = name.strip_prefix(GAME_ROOT).filter(|rest| !rest.is_empty()) else {
            continue;
        };
        if entry.is_dir() {
            continue;
        }
        let target = game.join(safe_relative(relative)?);
        if let Some(parent) = target.parent()
            && created_dirs.insert(parent.to_path_buf())
        {
            fs::create_dir_all(parent)?;
        }
        let mut out = BufWriter::with_capacity(ZIP_BUFFER, File::create(target)?);
        io::copy(&mut (&mut entry).take(MAX_ENTRY_BYTES), &mut out)?;
        out.flush()?;
    }
    Ok(())
}

pub fn is_instance_archive(path: &Path) -> bool {
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase);
    match extension.as_deref() {
        Some("mrpack") => true,
        Some("zip") => File::open(path)
            .ok()
            .and_then(|file| ZipArchive::new(BufReader::with_capacity(ZIP_BUFFER, file)).ok())
            .is_some_and(|mut archive| archive.by_name(MANIFEST).is_ok()),
        _ => false,
    }
}
