use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use image::imageops::FilterType;
use reqwest::Client;
use serde::Serialize;
use sha1::{Digest, Sha1};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::core::error::{Error, Result};
use crate::core::game::loader::LoaderKind;
use crate::core::instances::{ContentKind, Instance, InstanceStore, NewInstance};
use crate::core::modrinth::{self, ProjectVersion, safe_relative};
use crate::core::paths::Paths;

pub const MANIFEST: &str = "instance.json";
const GAME_ROOT: &str = "game/";
const INDEX_NAME: &str = "modrinth.index.json";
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
const THUMB_MAX_WIDTH: u32 = 320;
const THUMB_MAX_HEIGHT: u32 = 240;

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
    pub thumbnail: Option<PathBuf>,
    pub modified: u64,
}

fn modified(path: &Path) -> u64 {
    fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}

pub fn worlds(paths: &Paths, id: &str) -> Vec<World> {
    let Ok(entries) = fs::read_dir(paths.game(id).join("saves")) else {
        return Vec::new();
    };
    let mut worlds: Vec<World> = entries
        .flatten()
        .filter(|entry| entry.path().join("level.dat").is_file())
        .filter_map(|entry| {
            let folder = entry.file_name().to_str()?.to_owned();
            let icon = entry.path().join("icon.png");
            Some(World {
                modified: modified(&entry.path().join("level.dat")),
                icon: icon.is_file().then_some(icon),
                folder,
            })
        })
        .collect();
    worlds.sort_by_key(|world| std::cmp::Reverse(world.modified));
    worlds
}

fn ensure_thumbnail(source: &Path, thumb: &Path) -> Option<PathBuf> {
    if thumb.is_file() {
        return Some(thumb.to_path_buf());
    }
    let img = image::open(source).ok()?;
    let resized = img.resize(THUMB_MAX_WIDTH, THUMB_MAX_HEIGHT, FilterType::Triangle);
    if let Some(parent) = thumb.parent() {
        fs::create_dir_all(parent).ok()?;
    }
    let tmp = thumb.with_extension("tmp");
    let mut out = BufWriter::new(File::create(&tmp).ok()?);
    resized
        .to_rgb8()
        .write_to(&mut out, image::ImageFormat::Jpeg)
        .ok()?;
    out.flush().ok()?;
    fs::rename(&tmp, thumb).ok()?;
    Some(thumb.to_path_buf())
}

pub fn screenshots(paths: &Paths, id: &str) -> Vec<Screenshot> {
    let Ok(entries) = fs::read_dir(paths.game(id).join("screenshots")) else {
        return Vec::new();
    };
    let mut shots: Vec<Screenshot> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_str()?.to_owned();
            if !name.ends_with(".png") {
                return None;
            }
            let path = entry.path();
            let mtime = modified(&path);
            let key = hex::encode(Sha1::digest(format!("{name}:{mtime}").as_bytes()));
            let thumb = ensure_thumbnail(&path, &paths.screenshot_thumb(id, &key));
            Some(Screenshot {
                modified: mtime,
                thumbnail: thumb,
                path,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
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
        let kind = entry.file_type()?;
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), target)?;
        }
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
    let copy = store.create(NewInstance {
        name: name.to_owned(),
        game_version: source.game_version.clone(),
        loader: source.loader.clone(),
        memory_override: source.memory_override,
        icon: source.icon.clone(),
        pack: source.pack.clone(),
        installing: false,
    })?;
    let from = paths.game(id);
    let to = paths.game(&copy.id);
    if let Ok(entries) = fs::read_dir(&from) {
        for entry in entries.flatten() {
            let wanted = entry
                .file_name()
                .to_str()
                .and_then(part_of)
                .is_some_and(|part| parts.contains(&part));
            if !wanted {
                continue;
            }
            let target = to.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                copy_tree(&entry.path(), &target)?;
            } else {
                fs::copy(entry.path(), target)?;
            }
        }
    }
    store.update(&copy.id, |entry| {
        entry.content = source
            .content
            .iter()
            .filter(|record| parts.contains(&kind_part(record.kind)))
            .cloned()
            .collect();
        entry.lwjgl = source.lwjgl.clone();
        entry.block = source.block.clone();
        entry.background = source.background.clone();
        entry.notes = source.notes.clone();
        entry.hooks = source.hooks.clone();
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
            let mut input = BufReader::new(File::open(&path)?);
            io::copy(&mut input, writer)?;
        }
    }
    Ok(())
}

fn pack_key(kind: LoaderKind) -> &'static str {
    match kind {
        LoaderKind::Fabric => "fabric-loader",
        LoaderKind::Quilt => "quilt-loader",
        LoaderKind::Neoforge => "neoforge",
        LoaderKind::Forge => "forge",
    }
}

fn export_path(name: &str, extension: &str) -> Result<PathBuf> {
    let folder = dirs::download_dir()
        .or_else(|| dirs::home_dir().map(|home| home.join("Downloads")))
        .ok_or_else(|| io::Error::other("no downloads folder"))?;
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
    let mut writer = ZipWriter::new(BufWriter::new(File::create(&target)?));
    writer.start_file(MANIFEST, SimpleFileOptions::default())?;
    writer.write_all(&serde_json::to_vec_pretty(&instance)?)?;
    let game = paths.game(id);
    add_tree(&mut writer, &game, &game, GAME_ROOT, &|_| false)?;
    writer.finish()?.flush()?;
    Ok(target)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PackIndex {
    format_version: u32,
    game: &'static str,
    version_id: String,
    name: String,
    files: Vec<PackFile>,
    dependencies: HashMap<String, String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PackFile {
    path: String,
    hashes: HashMap<&'static str, String>,
    downloads: Vec<String>,
    file_size: u64,
}

pub async fn export_mrpack(
    http: &Client,
    paths: &Paths,
    store: &InstanceStore,
    id: &str,
) -> Result<PathBuf> {
    let instance = store.get(id)?;
    let game = paths.game(id);
    let ids: Vec<String> = instance
        .content
        .iter()
        .filter(|record| game.join(&record.file).is_file())
        .map(|record| record.version_id.clone())
        .collect();
    let versions = modrinth::versions_by_ids(http, &ids).await?;
    let by_version: HashMap<&str, &ProjectVersion> = versions
        .iter()
        .map(|version| (version.id.as_str(), version))
        .collect();
    let mut files = Vec::new();
    let mut packed = HashSet::new();
    for record in &instance.content {
        let Some(version) = by_version.get(record.version_id.as_str()).copied() else {
            continue;
        };
        let Some(file) = version.primary_file() else {
            continue;
        };
        let mut hashes = HashMap::from([("sha1", file.hashes.sha1.clone())]);
        if let Some(sha512) = &file.hashes.sha512 {
            hashes.insert("sha512", sha512.clone());
        }
        files.push(PackFile {
            path: record.file.clone(),
            hashes,
            downloads: vec![file.url.clone()],
            file_size: file.size,
        });
        packed.insert(PathBuf::from(&record.file));
    }
    let mut dependencies = HashMap::from([("minecraft".to_owned(), instance.game_version.clone())]);
    if let Some(loader) = &instance.loader {
        dependencies.insert(pack_key(loader.kind).to_owned(), loader.version.clone());
    }
    let index = PackIndex {
        format_version: 1,
        game: "minecraft",
        version_id: "1.0.0".to_owned(),
        name: instance.name.clone(),
        files,
        dependencies,
    };
    let target = export_path(&instance.name, "mrpack")?;
    let writer_target = target.clone();
    tokio::task::spawn_blocking(move || -> Result<()> {
        let mut writer = ZipWriter::new(BufWriter::new(File::create(&writer_target)?));
        writer.start_file(INDEX_NAME, SimpleFileOptions::default())?;
        writer.write_all(&serde_json::to_vec_pretty(&index)?)?;
        let exclude = |relative: &Path| packed.contains(relative) || relative.starts_with("saves");
        add_tree(&mut writer, &game, &game, "overrides/", &exclude)?;
        writer.finish()?.flush()?;
        Ok(())
    })
    .await??;
    Ok(target)
}

pub fn import_zip(paths: &Paths, store: &InstanceStore, archive: &Path) -> Result<Instance> {
    let mut zip = ZipArchive::new(BufReader::new(File::open(archive)?))?;
    let manifest: Instance = {
        let entry = zip
            .by_name(MANIFEST)
            .map_err(|_| Error::UnsafePack(MANIFEST.to_owned()))?;
        serde_json::from_reader(entry.take(MAX_MANIFEST_BYTES))?
    };
    let created = store.create(NewInstance {
        name: manifest.name.clone(),
        game_version: manifest.game_version.clone(),
        loader: manifest.loader.clone(),
        memory_override: manifest.memory_override,
        icon: manifest.icon.clone(),
        pack: manifest.pack.clone(),
        installing: false,
    })?;
    let game = paths.game(&created.id);
    let mut created_dirs = HashSet::new();
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index)?;
        let name = entry.name()?.into_owned();
        let Some(relative) = name.strip_prefix(GAME_ROOT).map(str::to_owned) else {
            continue;
        };
        if relative.is_empty() || entry.is_dir() {
            continue;
        }
        let target = game.join(safe_relative(&relative)?);
        if let Some(parent) = target.parent()
            && created_dirs.insert(parent.to_path_buf())
        {
            fs::create_dir_all(parent)?;
        }
        let mut out = BufWriter::new(File::create(target)?);
        io::copy(&mut (&mut entry).take(MAX_ENTRY_BYTES), &mut out)?;
        out.flush()?;
    }
    store.update(&created.id, |entry| {
        entry.content = manifest.content.clone();
        entry.lwjgl = manifest.lwjgl.clone();
        entry.block = manifest.block.clone();
        entry.background = manifest.background.clone();
        entry.notes = manifest.notes.clone();
    })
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
            .and_then(|file| ZipArchive::new(BufReader::new(file)).ok())
            .is_some_and(|mut archive| archive.by_name(MANIFEST).is_ok()),
        _ => false,
    }
}
