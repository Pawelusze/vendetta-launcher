use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use reqwest::Client;
use serde::Deserialize;
use sha1::{Digest, Sha1};
use tokio::sync::OnceCell;
use tokio::task::spawn_blocking;
use url::Url;
use zip::ZipArchive;

use super::download;
use super::install;
use super::meta::Latest;
use crate::error::{Error, Result};
use crate::paths::Paths;

const TEXTURE_ROOT: &str = "assets/minecraft/textures";
const SKIN_HOST: &str = "textures.minecraft.net";
const FONT_LAYOUT: &str = "assets/minecraft/font/include/default.json";
const FONT_LAYOUT_LIMIT: u64 = 256 * 1024;
const ZIP_BUFFER: usize = 64 * 1024;
const MAX_CACHED_ENTRIES: usize = 96;
const MAX_CACHED_SKINS: usize = 24;
const ARCHIVE_IDLE_TTL: Duration = Duration::from_secs(30);

type ClientArchive = Arc<Mutex<ZipArchive<BufReader<File>>>>;

#[derive(Deserialize)]
struct ManifestLatest {
    latest: Latest,
}

struct LruMap<V> {
    items: HashMap<String, (u64, V)>,
    tick: u64,
    capacity: usize,
}

impl<V> LruMap<V> {
    fn new(capacity: usize) -> Self {
        Self {
            items: HashMap::new(),
            tick: 0,
            capacity,
        }
    }

    fn get(&mut self, key: &str) -> Option<&V> {
        self.tick += 1;
        let stamp = self.tick;
        let entry = self.items.get_mut(key)?;
        entry.0 = stamp;
        Some(&entry.1)
    }

    fn contains(&self, key: &str) -> bool {
        self.items.contains_key(key)
    }

    fn insert(&mut self, key: String, value: V) {
        self.tick += 1;
        let stamp = self.tick;
        self.items.insert(key, (stamp, value));
        while self.items.len() > self.capacity {
            let Some(oldest) = self
                .items
                .iter()
                .min_by_key(|(_, (used, _))| *used)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            self.items.remove(&oldest);
        }
    }
}

struct OpenArchive {
    zip: ClientArchive,
    last_used: Instant,
}

pub struct TextureCache {
    version: OnceCell<String>,
    archive: Arc<tokio::sync::Mutex<Option<OpenArchive>>>,
    entries: Mutex<LruMap<Option<Vec<u8>>>>,
    skins: Mutex<LruMap<Vec<u8>>>,
    font: OnceCell<String>,
}

impl Default for TextureCache {
    fn default() -> Self {
        Self {
            version: OnceCell::new(),
            archive: Arc::new(tokio::sync::Mutex::new(None)),
            entries: Mutex::new(LruMap::new(MAX_CACHED_ENTRIES)),
            skins: Mutex::new(LruMap::new(MAX_CACHED_SKINS)),
            font: OnceCell::new(),
        }
    }
}

impl TextureCache {
    async fn client_version(&self, http: &Client, paths: &Paths) -> Result<&str> {
        let version = self
            .version
            .get_or_try_init(|| async {
                if let Some((version, _)) = cached_client_jar(paths).await {
                    return Ok::<_, Error>(version);
                }
                let latest = install::manifest(http, paths).await?.latest.release.clone();
                install::ensure_client(http, paths, &latest).await?;
                Ok(latest)
            })
            .await?;
        Ok(version.as_str())
    }

    async fn archive(&self, http: &Client, paths: &Paths) -> Result<(String, ClientArchive)> {
        let version = self.client_version(http, paths).await?.to_owned();
        let mut slot = self.archive.lock().await;
        if let Some(open) = slot.as_mut() {
            open.last_used = Instant::now();
            return Ok((version, Arc::clone(&open.zip)));
        }
        let jar = paths.client_jar(&version);
        let jar = if tokio::fs::try_exists(&jar).await.unwrap_or(false) {
            jar
        } else {
            install::ensure_client(http, paths, &version).await?
        };
        let opened = spawn_blocking(move || -> Result<ZipArchive<BufReader<File>>> {
            Ok(ZipArchive::new(BufReader::with_capacity(
                ZIP_BUFFER,
                File::open(jar)?,
            ))?)
        })
        .await??;
        let zip = Arc::new(Mutex::new(opened));
        *slot = Some(OpenArchive {
            zip: Arc::clone(&zip),
            last_used: Instant::now(),
        });
        // Release the 35k-entry ZIP central directory once texture lookups go idle.
        let holder = Arc::clone(&self.archive);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(ARCHIVE_IDLE_TTL).await;
                let mut guard = holder.lock().await;
                match guard.as_ref() {
                    Some(open) if open.last_used.elapsed() >= ARCHIVE_IDLE_TTL => {
                        *guard = None;
                        return;
                    }
                    Some(_) => {}
                    None => return,
                }
            }
        });
        Ok((version, zip))
    }
}

async fn cached_client_jar(paths: &Paths) -> Option<(String, PathBuf)> {
    let manifest_path = paths.version_manifest();
    let release = read_latest_release(&manifest_path).await?;
    let jar = paths.client_jar(&release);
    if tokio::fs::try_exists(&jar).await.ok()? {
        Some((release, jar))
    } else {
        None
    }
}

async fn read_latest_release(path: &std::path::Path) -> Option<String> {
    use tokio::io::AsyncReadExt;
    let mut file = tokio::fs::File::open(path).await.ok()?;
    let mut head = [0u8; 256];
    let n = file.read(&mut head).await.ok()?;
    // Mojang's version_manifest_v2.json starts with {"latest":{"release":"...","snapshot":"..."}}.
    if let Ok(prefix) = std::str::from_utf8(&head[..n])
        && let Some(start) = prefix.find("\"latest\"")
        && let Some(open) = prefix[start..].find('{')
        && let Some(close) = prefix[start + open..].find('}')
        && let Ok(latest) =
            serde_json::from_str::<Latest>(&prefix[start + open..=start + open + close])
    {
        return Some(latest.release);
    }
    let bytes = tokio::fs::read(path).await.ok()?;
    let manifest: ManifestLatest = serde_json::from_slice(&bytes).ok()?;
    Some(manifest.latest.release)
}

fn persist_textures_async(paths: Paths, version: String, items: Vec<(String, Vec<u8>)>) {
    if items.is_empty() {
        return;
    }
    tokio::spawn(async move {
        let root = paths.texture_cache_root();
        if let Ok(mut dirs) = tokio::fs::read_dir(&root).await {
            while let Ok(Some(entry)) = dirs.next_entry().await {
                if entry.file_name().to_str() != Some(version.as_str()) {
                    let _ = tokio::fs::remove_dir_all(entry.path()).await;
                }
            }
        }
        for (name, bytes) in items {
            let target = paths.texture_cache(&version, &name);
            let _ = download::write_atomic(&target, &bytes).await;
        }
    });
}

pub async fn read(
    http: &Client,
    paths: &Paths,
    cache: &TextureCache,
    names: Vec<String>,
) -> Result<Vec<u8>> {
    let pairs = read_pairs(http, paths, cache, names).await?;
    let refs: Vec<(&str, &[u8])> = pairs
        .iter()
        .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
        .collect();
    Ok(pack_bundle(&refs))
}

pub async fn read_map(
    http: &Client,
    paths: &Paths,
    cache: &TextureCache,
    names: Vec<String>,
) -> Result<HashMap<String, Vec<u8>>> {
    Ok(read_pairs(http, paths, cache, names)
        .await?
        .into_iter()
        .collect())
}

async fn read_pairs(
    http: &Client,
    paths: &Paths,
    cache: &TextureCache,
    names: Vec<String>,
) -> Result<Vec<(String, Vec<u8>)>> {
    let valid: Vec<String> = names
        .into_iter()
        .filter(|name| is_texture_name(name))
        .collect();

    let missing_mem: Vec<String> = {
        let guard = cache.entries.lock().unwrap_or_else(PoisonError::into_inner);
        valid
            .iter()
            .filter(|name| !guard.contains(name.as_str()))
            .cloned()
            .collect()
    };

    if !missing_mem.is_empty() {
        let version = cache.client_version(http, paths).await?.to_owned();
        let disk_reads = futures_util::future::join_all(missing_mem.iter().map(|name| {
            let path = paths.texture_cache(&version, name);
            async move { tokio::fs::read(path).await.ok().filter(|b| !b.is_empty()) }
        }))
        .await;

        let mut from_disk = Vec::new();
        let mut missing_disk = Vec::new();
        for (name, loaded) in missing_mem.into_iter().zip(disk_reads) {
            match loaded {
                Some(bytes) => from_disk.push((name, Some(bytes))),
                None => missing_disk.push(name),
            }
        }

        if !from_disk.is_empty() {
            let mut guard = cache.entries.lock().unwrap_or_else(PoisonError::into_inner);
            for (name, bytes) in from_disk {
                guard.insert(name, bytes);
            }
        }

        if !missing_disk.is_empty() {
            let (version, archive) = cache.archive(http, paths).await?;
            let extracted = spawn_blocking(move || extract(&archive, &missing_disk)).await??;
            let to_disk: Vec<(String, Vec<u8>)> = extracted
                .iter()
                .filter_map(|(name, bytes)| Some((name.clone(), bytes.clone()?)))
                .collect();
            {
                let mut guard = cache.entries.lock().unwrap_or_else(PoisonError::into_inner);
                for (name, bytes) in extracted {
                    guard.insert(name, bytes);
                }
            }
            persist_textures_async(paths.clone(), version, to_disk);
        }
    }

    let mut guard = cache.entries.lock().unwrap_or_else(PoisonError::into_inner);
    let mut pairs: Vec<(String, Vec<u8>)> = Vec::with_capacity(valid.len());
    for name in valid {
        if let Some(Some(bytes)) = guard.get(name.as_str()) {
            pairs.push((name, bytes.clone()));
        }
    }
    Ok(pairs)
}

pub async fn font_layout(http: &Client, paths: &Paths, cache: &TextureCache) -> Result<String> {
    Ok(cache
        .font
        .get_or_try_init(|| async {
            let version = cache.client_version(http, paths).await?.to_owned();
            let disk_path = paths.font_layout_cache(&version);
            if let Ok(cached) = tokio::fs::read_to_string(&disk_path).await
                && !cached.is_empty()
            {
                return Ok::<_, Error>(cached);
            }
            let (_, archive) = cache.archive(http, paths).await?;
            let text = spawn_blocking(move || -> Result<String> {
                let mut guard = archive.lock().unwrap_or_else(PoisonError::into_inner);
                let entry = guard.by_name(FONT_LAYOUT)?;
                let cap = usize::try_from(entry.size().min(FONT_LAYOUT_LIMIT)).unwrap_or(0);
                let mut text = String::with_capacity(cap);
                entry.take(FONT_LAYOUT_LIMIT).read_to_string(&mut text)?;
                Ok(text)
            })
            .await??;
            let persisted = text.clone();
            tokio::spawn(async move {
                let _ = download::write_atomic(&disk_path, persisted.as_bytes()).await;
            });
            Ok(text)
        })
        .await?
        .clone())
}

fn extract(
    archive: &Mutex<ZipArchive<BufReader<File>>>,
    names: &[String],
) -> Result<Vec<(String, Option<Vec<u8>>)>> {
    let mut guard = archive.lock().unwrap_or_else(PoisonError::into_inner);
    let mut found = Vec::with_capacity(names.len());
    for name in names {
        let Ok(mut entry) = guard.by_name(&format!("{TEXTURE_ROOT}/{name}.png")) else {
            found.push((name.clone(), None));
            continue;
        };
        let cap = usize::try_from(entry.size()).unwrap_or(0);
        let mut bytes = Vec::with_capacity(cap);
        entry.read_to_end(&mut bytes)?;
        found.push((name.clone(), Some(bytes)));
    }
    Ok(found)
}

fn pack_bundle(items: &[(&str, &[u8])]) -> Vec<u8> {
    let capacity: usize = items
        .iter()
        .map(|(name, bytes)| 8 + name.len() + bytes.len())
        .sum();
    let length = |len: usize| u32::try_from(len).unwrap_or(u32::MAX).to_le_bytes();
    let mut out = Vec::with_capacity(capacity);
    for (name, bytes) in items {
        out.extend_from_slice(&length(name.len()));
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&length(bytes.len()));
        out.extend_from_slice(bytes);
    }
    out
}

fn is_texture_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('/')
        && !name.ends_with('/')
        && !name.contains("//")
        && name
            .chars()
            .all(|character| matches!(character, 'a'..='z' | '0'..='9' | '_' | '/'))
}

pub async fn skin(
    http: &Client,
    paths: &Paths,
    cache: &TextureCache,
    url: &str,
) -> Result<Vec<u8>> {
    let parsed = skin_url(url)?;
    if let Some(cached) = cache
        .skins
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(url)
        .cloned()
    {
        return Ok(cached);
    }
    let disk_path = paths.skin_cache(&hex::encode(Sha1::digest(url.as_bytes())));
    let bytes = match tokio::fs::read(&disk_path).await {
        Ok(stored) if !stored.is_empty() => stored,
        _ => {
            let fetched = http
                .get(parsed)
                .send()
                .await?
                .error_for_status()?
                .bytes()
                .await?
                .to_vec();
            let _ = download::write_atomic(&disk_path, &fetched).await;
            fetched
        }
    };
    cache
        .skins
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(url.to_owned(), bytes.clone());
    Ok(bytes)
}

fn skin_url(url: &str) -> Result<Url> {
    Url::parse(url)
        .ok()
        .filter(|parsed| parsed.scheme() == "https" && parsed.host_str() == Some(SKIN_HOST))
        .ok_or_else(|| Error::InvalidTextureSource(url.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texture_names_cannot_leave_the_texture_root() {
        assert!(is_texture_name("block/dirt"));
        assert!(!is_texture_name("../secret"));
        assert!(!is_texture_name("/block/dirt"));
        assert!(!is_texture_name("block//dirt"));
        assert!(!is_texture_name("block/Dirt.png"));
    }

    #[test]
    fn lru_map_evicts_least_recently_used() {
        let mut cache = LruMap::new(2);
        cache.insert("a".to_owned(), 1);
        cache.insert("b".to_owned(), 2);
        assert_eq!(cache.get("a"), Some(&1));
        cache.insert("c".to_owned(), 3);
        assert!(cache.contains("a"));
        assert!(!cache.contains("b"));
        assert!(cache.contains("c"));
    }

    #[test]
    fn bundle_packs_length_prefixed_entries() {
        let packed = pack_bundle(&[("block/dirt", &[1, 2, 3]), ("a", &[9])]);
        assert_eq!(packed.len(), (8 + 10 + 3) + (8 + 1 + 1));
        assert_eq!(u32::from_le_bytes(packed[0..4].try_into().unwrap()), 10);
        assert_eq!(&packed[4..14], b"block/dirt");
        assert_eq!(u32::from_le_bytes(packed[14..18].try_into().unwrap()), 3);
        assert_eq!(&packed[18..21], &[1, 2, 3]);
    }

    #[test]
    fn skins_only_come_from_the_official_host() {
        assert!(skin_url("https://textures.minecraft.net/texture/a").is_ok());
        for url in [
            "https://evil.example/a.png",
            "http://textures.minecraft.net/a",
            "https://textures.minecraft.net.evil.example/a",
        ] {
            assert!(skin_url(url).is_err(), "{url}");
        }
    }
}
