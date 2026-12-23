use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, RwLock};
use std::time::SystemTime;

use futures_util::future::try_join_all;
use reqwest::Client;
use serde::Serialize;
use sha1::{Digest, Sha1};
use tokio::fs;
use tokio::task::spawn_blocking;

use super::{
    DependencyKind, Project, ProjectVersion, compatible_by_hash, compatible_tags, is_allowed,
    projects, version, versions, versions_by_ids,
};
use crate::error::{Error, Result};
use crate::game::download;
use crate::game::loader::LoaderKind;
use crate::instances::{ContentKind, ContentRecord, Instance, files};
use crate::paths::{Paths, safe_relative};

const HASH_BUFFER: usize = 64 * 1024;
const MAX_HASH_CACHE: usize = 2048;
const MAX_HASH_THREADS: usize = 4;

type FileFingerprint = (u64, SystemTime);
type HashJob = (usize, Option<FileFingerprint>, Result<String>);
static HASH_CACHE: LazyLock<RwLock<HashMap<PathBuf, (FileFingerprint, String)>>> =
    LazyLock::new(RwLock::default);

pub async fn install(
    http: &Client,
    paths: &Paths,
    instance: &Instance,
    project_id: String,
    version_id: Option<String>,
    report: impl FnMut(u64, u64),
) -> Result<Vec<ContentRecord>> {
    let (chosen, mut by_id) = resolve(http, instance, project_id, version_id).await?;
    let missing_ids: Vec<String> = chosen
        .iter()
        .map(|item| item.project_id.clone())
        .filter(|id| !by_id.contains_key(id.as_str()))
        .collect();
    if !missing_ids.is_empty() {
        for project in projects(http, &missing_ids).await? {
            by_id.insert(project.id.clone(), project);
        }
    }

    let game = paths.game(&instance.id);
    let mut records = Vec::with_capacity(chosen.len());
    let mut items = Vec::with_capacity(chosen.len());
    for picked in &chosen {
        let project = by_id
            .get(picked.project_id.as_str())
            .ok_or_else(|| Error::NoCompatibleVersion(picked.project_id.clone()))?;
        let kind = ContentKind::from_project_type(&project.project_type)
            .ok_or_else(|| Error::NoCompatibleVersion(project.title.clone()))?;
        let file = picked
            .primary_file()
            .ok_or_else(|| Error::NoCompatibleVersion(project.title.clone()))?;
        ensure_plain_file(&file.filename, &file.url)?;
        let relative = format!("{}/{}", kind.folder(), file.filename);
        items.push(file.item(game.join(&relative)));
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

fn hash_with_buffer(path: &Path, buffer: &mut [u8]) -> Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha1::new();
    loop {
        match file.read(buffer)? {
            0 => return Ok(hex::encode(hasher.finalize())),
            read => hasher.update(&buffer[..read]),
        }
    }
}

fn fingerprint(path: &Path) -> Option<FileFingerprint> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.len(), meta.modified().ok()?))
}

pub(crate) fn hash_files_cached(paths: &[PathBuf]) -> Vec<Result<String>> {
    let mut results: Vec<Option<Result<String>>> = (0..paths.len()).map(|_| None).collect();
    let mut missing: Vec<(usize, &Path, Option<FileFingerprint>)> = Vec::new();
    {
        let cache = HASH_CACHE.read().expect("hash cache lock");
        for (index, path) in paths.iter().enumerate() {
            let stamp = fingerprint(path);
            if let Some(fp) = stamp
                && let Some((cached_fp, hash)) = cache.get(path)
                && *cached_fp == fp
            {
                results[index] = Some(Ok(hash.clone()));
                continue;
            }
            missing.push((index, path.as_path(), stamp));
        }
    }

    if !missing.is_empty() {
        let threads = std::thread::available_parallelism()
            .map_or(1, usize::from)
            .min(MAX_HASH_THREADS)
            .min(missing.len());

        let computed: Vec<HashJob> = if threads <= 1 {
            let mut buffer = vec![0u8; HASH_BUFFER];
            missing
                .into_iter()
                .map(|(index, path, stamp)| (index, stamp, hash_with_buffer(path, &mut buffer)))
                .collect()
        } else {
            let chunk_size = missing.len().div_ceil(threads);
            let chunks: Vec<Vec<HashJob>> = std::thread::scope(|scope| {
                let handles: Vec<_> = missing
                    .chunks(chunk_size)
                    .map(|slice| {
                        scope.spawn(move || {
                            let mut buffer = vec![0u8; HASH_BUFFER];
                            slice
                                .iter()
                                .map(|&(index, path, stamp)| {
                                    (index, stamp, hash_with_buffer(path, &mut buffer))
                                })
                                .collect::<Vec<_>>()
                        })
                    })
                    .collect();
                handles
                    .into_iter()
                    .map(|handle| handle.join().expect("hash worker"))
                    .collect()
            });
            chunks.into_iter().flatten().collect()
        };

        let mut cache = HASH_CACHE.write().expect("hash cache lock");
        if cache.len() + computed.len() > MAX_HASH_CACHE {
            cache.clear();
        }
        for (index, stamp, outcome) in computed {
            if let (Some(fp), Ok(hash)) = (stamp, &outcome) {
                cache.insert(paths[index].clone(), (fp, hash.clone()));
            }
            results[index] = Some(outcome);
        }
    }

    results
        .into_iter()
        .map(|slot| slot.expect("every path resolved"))
        .collect()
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
        let unknown = std::fs::read_dir(game.join("mods")).map_or(0, |entries| {
            entries
                .flatten()
                .filter_map(|entry| entry.file_name().to_str().map(str::to_owned))
                .map(|name| name.trim_end_matches(".disabled").to_owned())
                .filter(|name| files::has_extension(name, "jar"))
                .filter(|name| !known.contains(&format!("mods/{name}")))
                .count()
        });
        let mut pending = Vec::with_capacity(records.len());
        let mut file_paths = Vec::with_capacity(records.len());
        for record in records {
            let active = game.join(safe_relative(&record.file)?);
            let disabled = PathBuf::from(format!("{}.disabled", active.display()));
            let existing = if active.is_file() {
                active.clone()
            } else if disabled.is_file() {
                disabled.clone()
            } else {
                continue;
            };
            file_paths.push(existing);
            pending.push((record, active, disabled));
        }
        let hashes = hash_files_cached(&file_paths);
        let mut tracked = Vec::with_capacity(pending.len());
        for ((record, active, disabled), hash) in pending.into_iter().zip(hashes) {
            tracked.push(Tracked {
                record,
                active,
                disabled,
                hash: hash?,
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
    compatible_by_hash(http, hashes, compatible_tags(loader), game_version).await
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
    let mut updated: HashMap<usize, (String, String)> = HashMap::new();
    for (index, item) in tracked.iter().enumerate() {
        let Some(version) = found
            .get(&item.hash)
            .filter(|version| version.id != item.record.version_id)
        else {
            continue;
        };
        let file = version
            .primary_file()
            .ok_or_else(|| Error::NoCompatibleVersion(item.record.title.clone()))?;
        ensure_plain_file(&file.filename, &file.url)?;
        let relative = format!("mods/{}", file.filename);
        items.push(file.item(game.join(&relative)));
        updated.insert(index, (relative, version.id.clone()));
    }
    download::fetch_all(http, download::missing(items).await?, |_, _| {}).await?;

    let mut content: Vec<ContentRecord> = instance
        .content
        .iter()
        .filter(|record| record.kind != ContentKind::Mod)
        .cloned()
        .collect();
    for (index, item) in tracked.into_iter().enumerate() {
        let mut record = item.record;
        if let Some((file, version)) = updated.remove(&index) {
            if item.active.is_file() && game.join(&file) != item.active {
                fs::remove_file(&item.active).await?;
            }
            if item.disabled.is_file() {
                fs::remove_file(&item.disabled).await?;
            }
            record.file = file;
            record.version_id = version;
        } else if !found.contains_key(&item.hash) && item.active.is_file() {
            fs::rename(&item.active, &item.disabled).await?;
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
) -> Result<(Vec<ProjectVersion>, HashMap<String, Project>)> {
    let mut seen: HashSet<String> = instance
        .content
        .iter()
        .map(|record| record.project_id.clone())
        .collect();
    let mut frontier = vec![(Some(project_id), version_id)];
    let mut chosen = Vec::new();
    let mut known_projects: HashMap<String, Project> = HashMap::new();

    while !frontier.is_empty() {
        let mut pinned_ids = Vec::new();
        let mut unpinned_ids = Vec::new();
        for (project, pinned) in std::mem::take(&mut frontier) {
            if project.as_ref().is_some_and(|id| seen.contains(id)) {
                continue;
            }
            match (pinned, project) {
                (Some(id), _) => pinned_ids.push(id),
                (None, Some(id)) => unpinned_ids.push(id),
                (None, None) => {}
            }
        }
        pinned_ids.sort_unstable();
        pinned_ids.dedup();
        unpinned_ids.sort_unstable();
        unpinned_ids.dedup();

        let (pinned_versions, unpinned_versions) = tokio::try_join!(
            versions_by_ids(http, &pinned_ids),
            resolve_unpinned_batch(http, instance, &unpinned_ids, &mut known_projects),
        )?;

        for picked in pinned_versions.into_iter().chain(unpinned_versions) {
            if !seen.insert(picked.project_id.clone()) {
                continue;
            }
            frontier.extend(
                picked
                    .dependencies_of(DependencyKind::Required)
                    .map(|dependency| {
                        (dependency.project_id.clone(), dependency.version_id.clone())
                    }),
            );
            chosen.push(picked);
        }
    }
    Ok((chosen, known_projects))
}

async fn resolve_unpinned_batch(
    http: &Client,
    instance: &Instance,
    project_ids: &[String],
    known_projects: &mut HashMap<String, Project>,
) -> Result<Vec<ProjectVersion>> {
    if project_ids.is_empty() {
        return Ok(Vec::new());
    }
    let missing: Vec<String> = project_ids
        .iter()
        .filter(|id| !known_projects.contains_key(id.as_str()))
        .cloned()
        .collect();
    if !missing.is_empty() {
        for project in projects(http, &missing).await? {
            known_projects.insert(project.id.clone(), project);
        }
    }

    let lookups = project_ids
        .iter()
        .map(|id| {
            let project = known_projects
                .get(id.as_str())
                .ok_or_else(|| Error::NoCompatibleVersion(id.clone()))?;
            let is_mod =
                ContentKind::from_project_type(&project.project_type) == Some(ContentKind::Mod);
            let loaders = match (is_mod, &instance.loader) {
                (true, Some(loader)) => compatible_tags(loader.kind),
                (true, None) => return Err(Error::NoCompatibleVersion(project.title.clone())),
                (false, _) => &[],
            };
            Ok((id.as_str(), project.title.as_str(), loaders))
        })
        .collect::<Result<Vec<_>>>()?;

    try_join_all(lookups.into_iter().map(|(id, title, loaders)| async move {
        let found = versions(http, id, loaders, &[instance.game_version.as_str()]).await?;
        found
            .iter()
            .find(|version| version.version_type == "release")
            .or(found.first())
            .cloned()
            .ok_or_else(|| Error::NoCompatibleVersion(title.to_owned()))
    }))
    .await
}

const SHADER_LOADERS: [&str; 4] = ["iris", "optifine", "canvas", "vanilla"];
const PACK_LOADERS: [&str; 1] = ["minecraft"];

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Update {
    pub file: String,
    pub version_id: String,
    pub version_name: String,
}

pub async fn updates(http: &Client, paths: &Paths, instance: &Instance) -> Result<Vec<Update>> {
    if instance.content.is_empty() {
        return Ok(Vec::new());
    }
    let game = paths.game(&instance.id);
    let records = instance.content.clone();
    let hashed: Vec<(ContentRecord, String)> = spawn_blocking(move || {
        let file_paths: Vec<PathBuf> = records
            .iter()
            .map(|record| game.join(&record.file))
            .collect();
        let hashes = hash_files_cached(&file_paths);
        records
            .into_iter()
            .zip(hashes)
            .filter_map(|(record, hash)| Some((record, hash.ok()?)))
            .collect()
    })
    .await?;
    let pending: Vec<_> = ContentKind::ALL
        .into_iter()
        .filter_map(|kind| {
            let loaders = match kind {
                ContentKind::Mod => compatible_tags(instance.loader.as_ref()?.kind),
                ContentKind::Resourcepack => &PACK_LOADERS,
                ContentKind::Shader => &SHADER_LOADERS,
            };
            let group: Vec<&(ContentRecord, String)> = hashed
                .iter()
                .filter(|(record, _)| record.kind == kind)
                .collect();
            (!group.is_empty()).then_some((loaders, group))
        })
        .collect();
    let results = try_join_all(pending.into_iter().map(|(loaders, group)| async move {
        let hashes = group.iter().map(|(_, hash)| hash.clone()).collect();
        let latest = compatible_by_hash(http, hashes, loaders, &instance.game_version).await?;
        Ok::<_, Error>((group, latest))
    }))
    .await?;
    let mut found = Vec::new();
    for (group, latest) in results {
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
    let was_disabled = !fs::try_exists(&old_active).await? && fs::try_exists(&old_disabled).await?;
    download::fetch_all(http, vec![primary.item(game.join(&relative))], |_, _| {}).await?;
    if relative != record.file {
        for old in [&old_active, &old_disabled] {
            if fs::try_exists(old).await? {
                fs::remove_file(old).await?;
            }
        }
    }
    if was_disabled {
        fs::rename(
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
    if instance.content.is_empty() {
        return Ok(HashMap::new());
    }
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
                .dependencies_of(DependencyKind::Required)
                .filter_map(|dependency| dependency.project_id.clone())
                .collect();
            (version.project_id, required)
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parallel_hash_cache_matches_and_invalidates_on_change() {
        let dir = std::env::temp_dir().join(format!("cobble-hash-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = dir.join("a.jar");
        let b = dir.join("b.jar");
        std::fs::write(&a, b"alpha").unwrap();
        std::fs::write(&b, b"beta").unwrap();
        let first = hash_files_cached(&[a.clone(), b.clone()]);
        assert_eq!(
            first[0].as_ref().unwrap(),
            &hex::encode(Sha1::digest(b"alpha"))
        );
        assert_eq!(
            first[1].as_ref().unwrap(),
            &hex::encode(Sha1::digest(b"beta"))
        );
        // Second call hits cache
        let second = hash_files_cached(&[a.clone(), b.clone()]);
        assert_eq!(second[0].as_ref().unwrap(), first[0].as_ref().unwrap());
        // Modify size -> cache invalidates automatically
        std::fs::write(&a, b"alpha-updated").unwrap();
        let third = hash_files_cached(std::slice::from_ref(&a));
        assert_eq!(
            third[0].as_ref().unwrap(),
            &hex::encode(Sha1::digest(b"alpha-updated"))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
