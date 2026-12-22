use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use reqwest::Client;
use serde::Serialize;
use sha1::{Digest, Sha1};
use tokio::task::spawn_blocking;

use super::{
    Project, ProjectVersion, compatible_by_hash, compatible_tags, is_allowed, projects,
    safe_relative, version, versions, versions_by_ids,
};
use crate::core::error::{Error, Result};
use crate::core::game::download::{self, Item};
use crate::core::game::loader::LoaderKind;
use crate::core::instances::{ContentKind, ContentRecord, Instance};
use crate::core::paths::Paths;

const REQUIRED: &str = "required";
const HASH_BUFFER: usize = 64 * 1024;
const SHADER_LOADERS: [&str; 4] = ["iris", "optifine", "canvas", "vanilla"];
const PACK_LOADERS: [&str; 1] = ["minecraft"];

pub async fn install(
    http: &Client,
    paths: &Paths,
    instance: &Instance,
    project_id: String,
    version_id: Option<String>,
    report: impl FnMut(u64, u64),
) -> Result<Vec<ContentRecord>> {
    let chosen = resolve(http, instance, project_id, version_id).await?;
    let ids: Vec<String> = chosen.iter().map(|item| item.project_id.clone()).collect();
    let details = projects(http, &ids).await?;
    let by_id: HashMap<&str, &Project> = details
        .iter()
        .map(|project| (project.id.as_str(), project))
        .collect();

    let game = paths.game(&instance.id);
    let mut records = Vec::with_capacity(chosen.len());
    let mut items = Vec::with_capacity(chosen.len());
    for picked in &chosen {
        let project = by_id
            .get(picked.project_id.as_str())
            .copied()
            .ok_or_else(|| Error::NoCompatibleVersion(picked.project_id.clone()))?;
        let kind = ContentKind::from_project_type(&project.project_type)
            .ok_or_else(|| Error::NoCompatibleVersion(project.title.clone()))?;
        let file = picked
            .primary_file()
            .ok_or_else(|| Error::NoCompatibleVersion(project.title.clone()))?;
        ensure_plain_file(&file.filename, &file.url)?;
        let relative = format!("{}/{}", kind.folder(), file.filename);
        items.push(Item {
            url: file.url.clone(),
            path: game.join(&relative),
            sha1: Some(file.hashes.sha1.clone()),
            sha512: file.hashes.sha512.clone(),
            size: Some(file.size),
            executable: false,
        });
        records.push(ContentRecord {
            file: relative,
            kind,
            project_id: project.id.clone(),
            version_id: picked.id.clone(),
            title: project.title.clone(),
            icon: project.icon_url.clone(),
        });
    }

    download::fetch_all(http, download::missing(items).await?, report).await?;
    Ok(records)
}

fn ensure_plain_file(name: &str, url: &str) -> Result<()> {
    let single = safe_relative(name)?.components().count() == 1;
    if single && is_allowed(url) {
        Ok(())
    } else {
        Err(Error::UnsafePack(name.to_owned()))
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Compatibility {
    pub compatible: usize,
    pub unknown: usize,
    pub blocked: Vec<String>,
}

struct Tracked {
    record: ContentRecord,
    active: PathBuf,
    disabled: PathBuf,
    hash: String,
}

fn hash_file(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let mut buffer = [0; HASH_BUFFER];
    let mut hasher = Sha1::new();
    loop {
        match file.read(&mut buffer)? {
            0 => return Ok(hex::encode(hasher.finalize())),
            read => hasher.update(&buffer[..read]),
        }
    }
}

async fn tracked_mods(paths: &Paths, instance: &Instance) -> Result<(Vec<Tracked>, usize)> {
    let game = paths.game(&instance.id);
    let records: Vec<ContentRecord> = instance
        .content
        .iter()
        .filter(|record| record.kind == ContentKind::Mod)
        .cloned()
        .collect();
    spawn_blocking(move || {
        let known: HashSet<String> = records.iter().map(|record| record.file.clone()).collect();
        let unknown = fs::read_dir(game.join("mods"))
            .map(|entries| {
                entries
                    .flatten()
                    .filter_map(|entry| entry.file_name().to_str().map(str::to_owned))
                    .filter(|name| name.ends_with(".jar") || name.ends_with(".jar.disabled"))
                    .filter(|name| {
                        !known.contains(&format!("mods/{}", name.trim_end_matches(".disabled")))
                    })
                    .count()
            })
            .unwrap_or(0);
        let mut tracked = Vec::with_capacity(records.len());
        for record in records {
            let active = game.join(safe_relative(&record.file)?);
            let disabled = PathBuf::from(format!("{}.disabled", active.display()));
            let Some(existing) = [&active, &disabled].into_iter().find(|path| path.is_file())
            else {
                continue;
            };
            let hash = hash_file(existing)?;
            tracked.push(Tracked {
                record,
                active,
                disabled,
                hash,
            });
        }
        Ok::<_, Error>((tracked, unknown))
    })
    .await?
}

async fn matches_for(
    http: &Client,
    tracked: &[Tracked],
    game_version: &str,
    loader: Option<LoaderKind>,
) -> Result<HashMap<String, ProjectVersion>> {
    let Some(loader) = loader else {
        return Ok(HashMap::new());
    };
    if tracked.is_empty() {
        return Ok(HashMap::new());
    }
    let hashes = tracked.iter().map(|item| item.hash.clone()).collect();
    compatible_by_hash(http, hashes, &compatible_tags(loader), game_version).await
}

pub async fn check(
    http: &Client,
    paths: &Paths,
    instance: &Instance,
    game_version: &str,
    loader: Option<LoaderKind>,
) -> Result<Compatibility> {
    let (tracked, unknown) = tracked_mods(paths, instance).await?;
    let found = matches_for(http, &tracked, game_version, loader).await?;
    let blocked: Vec<String> = tracked
        .iter()
        .filter(|item| !found.contains_key(&item.hash))
        .map(|item| item.record.title.clone())
        .collect();
    Ok(Compatibility {
        compatible: tracked.len() - blocked.len(),
        unknown,
        blocked,
    })
}

pub async fn migrate(
    http: &Client,
    paths: &Paths,
    instance: &Instance,
    game_version: &str,
    loader: Option<LoaderKind>,
) -> Result<Vec<ContentRecord>> {
    let (tracked, _) = tracked_mods(paths, instance).await?;
    let found = matches_for(http, &tracked, game_version, loader).await?;
    let game = paths.game(&instance.id);
    let mut items = Vec::new();
    let mut replaced: Vec<(usize, String, String)> = Vec::new();
    for (index, item) in tracked.iter().enumerate() {
        let Some(version) = found.get(&item.hash) else {
            continue;
        };
        if version.id == item.record.version_id {
            continue;
        }
        let file = version
            .primary_file()
            .ok_or_else(|| Error::NoCompatibleVersion(item.record.title.clone()))?;
        ensure_plain_file(&file.filename, &file.url)?;
        let relative = format!("mods/{}", file.filename);
        items.push(Item {
            url: file.url.clone(),
            path: game.join(&relative),
            sha1: Some(file.hashes.sha1.clone()),
            sha512: file.hashes.sha512.clone(),
            size: Some(file.size),
            executable: false,
        });
        replaced.push((index, relative, version.id.clone()));
    }
    download::fetch_all(http, download::missing(items).await?, |_, _| {}).await?;

    let mut content: Vec<ContentRecord> = instance
        .content
        .iter()
        .filter(|record| record.kind != ContentKind::Mod)
        .cloned()
        .collect();
    let mut updated: HashMap<usize, (String, String)> = replaced
        .into_iter()
        .map(|(index, file, version)| (index, (file, version)))
        .collect();
    for (index, item) in tracked.into_iter().enumerate() {
        let mut record = item.record;
        if let Some((file, version)) = updated.remove(&index) {
            if item.active.is_file() && game.join(&file) != item.active {
                tokio::fs::remove_file(&item.active).await?;
            }
            if item.disabled.is_file() {
                tokio::fs::remove_file(&item.disabled).await?;
            }
            record.file = file;
            record.version_id = version;
        } else if !found.contains_key(&item.hash) && item.active.is_file() {
            tokio::fs::rename(&item.active, &item.disabled).await?;
        }
        content.push(record);
    }
    Ok(content)
}

async fn resolve(
    http: &Client,
    instance: &Instance,
    project_id: String,
    version_id: Option<String>,
) -> Result<Vec<ProjectVersion>> {
    let mut seen: HashSet<String> = instance
        .content
        .iter()
        .map(|record| record.project_id.clone())
        .collect();
    let mut queue = vec![(Some(project_id), version_id)];
    let mut chosen = Vec::new();

    while let Some((project, pinned)) = queue.pop() {
        if project.as_ref().is_some_and(|id| seen.contains(id)) {
            continue;
        }
        let picked = match (pinned, project) {
            (Some(id), _) => version(http, &id).await?,
            (None, Some(id)) => best_version(http, instance, &id).await?,
            (None, None) => continue,
        };
        if !seen.insert(picked.project_id.clone()) {
            continue;
        }
        queue.extend(
            picked
                .dependencies
                .iter()
                .filter(|dependency| dependency.dependency_type == REQUIRED)
                .map(|dependency| (dependency.project_id.clone(), dependency.version_id.clone())),
        );
        chosen.push(picked);
    }
    Ok(chosen)
}

async fn best_version(
    http: &Client,
    instance: &Instance,
    project_id: &str,
) -> Result<ProjectVersion> {
    let project = super::project(http, project_id).await?;
    let is_mod = project.project_type == "mod";
    let loaders = match (is_mod, &instance.loader) {
        (true, Some(loader)) => compatible_tags(loader.kind),
        (true, None) => return Err(Error::NoCompatibleVersion(project.title)),
        _ => Vec::new(),
    };
    let found = versions(
        http,
        project_id,
        &loaders,
        &[instance.game_version.as_str()],
    )
    .await?;
    found
        .iter()
        .find(|version| version.version_type == "release")
        .or(found.first())
        .cloned()
        .ok_or(Error::NoCompatibleVersion(project.title))
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Update {
    pub file: String,
    pub version_id: String,
    pub version_name: String,
}

pub async fn updates(http: &Client, paths: &Paths, instance: &Instance) -> Result<Vec<Update>> {
    let game = paths.game(&instance.id);
    let records = instance.content.clone();
    let hashed: Vec<(ContentRecord, String)> = spawn_blocking(move || {
        records
            .into_iter()
            .filter_map(|record| {
                let path = game.join(&record.file);
                let hash = hash_file(&path).ok()?;
                Some((record, hash))
            })
            .collect()
    })
    .await?;
    let mut found = Vec::new();
    for kind in ContentKind::ALL {
        let loaders: Vec<&str> = match kind {
            ContentKind::Mod => match &instance.loader {
                Some(loader) => compatible_tags(loader.kind),
                None => continue,
            },
            ContentKind::Resourcepack => PACK_LOADERS.to_vec(),
            ContentKind::Shader => SHADER_LOADERS.to_vec(),
        };
        let group: Vec<&(ContentRecord, String)> = hashed
            .iter()
            .filter(|(record, _)| record.kind == kind)
            .collect();
        if group.is_empty() {
            continue;
        }
        let hashes = group.iter().map(|(_, hash)| hash.clone()).collect();
        let latest = compatible_by_hash(http, hashes, &loaders, &instance.game_version).await?;
        for (record, hash) in group {
            if let Some(version) = latest
                .get(hash)
                .filter(|version| version.id != record.version_id)
            {
                found.push(Update {
                    file: record.file.clone(),
                    version_id: version.id.clone(),
                    version_name: version.version_number.clone(),
                });
            }
        }
    }
    Ok(found)
}

pub async fn update(
    http: &Client,
    paths: &Paths,
    instance: &Instance,
    file: &str,
    version_id: &str,
) -> Result<ContentRecord> {
    let record = instance
        .content
        .iter()
        .find(|record| record.file == file)
        .cloned()
        .ok_or_else(|| Error::UnsafePack(file.to_owned()))?;
    let picked = version(http, version_id).await?;
    if picked.project_id != record.project_id {
        return Err(Error::UnsafePack(version_id.to_owned()));
    }
    let primary = picked
        .primary_file()
        .ok_or_else(|| Error::NoCompatibleVersion(record.title.clone()))?;
    ensure_plain_file(&primary.filename, &primary.url)?;
    let game = paths.game(&instance.id);
    let relative = format!("{}/{}", record.kind.folder(), primary.filename);
    let old_active = game.join(&record.file);
    let old_disabled = game.join(format!("{}.disabled", record.file));
    let was_disabled = !old_active.exists() && old_disabled.exists();
    download::fetch_all(
        http,
        vec![Item {
            url: primary.url.clone(),
            path: game.join(&relative),
            sha1: Some(primary.hashes.sha1.clone()),
            sha512: primary.hashes.sha512.clone(),
            size: Some(primary.size),
            executable: false,
        }],
        |_, _| {},
    )
    .await?;
    if relative != record.file {
        for old in [&old_active, &old_disabled] {
            if old.exists() {
                tokio::fs::remove_file(old).await?;
            }
        }
    }
    if was_disabled {
        tokio::fs::rename(
            game.join(&relative),
            game.join(format!("{relative}.disabled")),
        )
        .await?;
    }
    Ok(ContentRecord {
        file: relative,
        version_id: picked.id,
        ..record
    })
}

pub async fn requirements(
    http: &Client,
    instance: &Instance,
) -> Result<HashMap<String, Vec<String>>> {
    let ids: Vec<String> = instance
        .content
        .iter()
        .map(|record| record.version_id.clone())
        .collect();
    let versions = versions_by_ids(http, &ids).await?;
    Ok(versions
        .into_iter()
        .map(|version| {
            let required = version
                .dependencies
                .into_iter()
                .filter(|dependency| dependency.dependency_type == REQUIRED)
                .filter_map(|dependency| dependency.project_id)
                .collect();
            (version.project_id, required)
        })
        .collect())
}
