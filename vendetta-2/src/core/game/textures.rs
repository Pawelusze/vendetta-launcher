use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read};
use std::sync::{Arc, Mutex, RwLock};

use reqwest::Client;
use sha1::{Digest, Sha1};
use tokio::sync::OnceCell;
use tokio::task::spawn_blocking;
use url::Url;
use zip::ZipArchive;

use super::download;
use super::install;
use super::meta::VersionManifest;
use crate::core::error::{Error, Result};
use crate::core::paths::Paths;

const TEXTURE_ROOT: &str = "assets/minecraft/textures";
const SKIN_HOST: &str = "textures.minecraft.net";
const FONT_LAYOUT: &str = "assets/minecraft/font/include/default.json";
const FONT_LAYOUT_LIMIT: u64 = 256 * 1024;

pub struct TextureCache {
    archive: OnceCell<Arc<Mutex<ZipArchive<BufReader<File>>>>>,
    entries: Arc<RwLock<HashMap<String, Option<Vec<u8>>>>>,
    skins: Arc<RwLock<HashMap<String, Vec<u8>>>>,
    font: OnceCell<String>,
}

impl Default for TextureCache {
    fn default() -> Self {
        Self::new()
    }
}

impl TextureCache {
    pub fn new() -> Self {
        Self {
            archive: OnceCell::new(),
            entries: Arc::new(RwLock::new(HashMap::new())),
            skins: Arc::new(RwLock::new(HashMap::new())),
            font: OnceCell::new(),
        }
    }

    async fn archive(
        &self,
        http: &Client,
        paths: &Paths,
    ) -> Result<Arc<Mutex<ZipArchive<BufReader<File>>>>> {
        Ok(Arc::clone(
            self.archive
                .get_or_try_init(|| async {
                    let jar = match cached_client_jar(paths).await {
                        Some(path) => path,
                        None => {
                            let latest = install::manifest(http, paths).await?.latest.release;
                            install::ensure_client(http, paths, &latest).await?
                        }
                    };
                    let opened = spawn_blocking(move || -> Result<ZipArchive<BufReader<File>>> {
                        Ok(ZipArchive::new(BufReader::new(File::open(jar)?))?)
                    })
                    .await??;
                    Ok::<_, Error>(Arc::new(Mutex::new(opened)))
                })
                .await?,
        ))
    }
}

async fn cached_client_jar(paths: &Paths) -> Option<std::path::PathBuf> {
    let bytes = tokio::fs::read(paths.version_manifest()).await.ok()?;
    let manifest: VersionManifest = serde_json::from_slice(&bytes).ok()?;
    let jar = paths.client_jar(&manifest.latest.release);
    if tokio::fs::try_exists(&jar).await.ok()? {
        Some(jar)
    } else {
        None
    }
}

pub async fn read(
    http: &Client,
    paths: &Paths,
    cache: &TextureCache,
    names: Vec<String>,
) -> Result<Vec<u8>> {
    let valid: Vec<String> = names
        .into_iter()
        .filter(|name| is_texture_name(name))
        .collect();

    let missing: Vec<String> = {
        let guard = cache
            .entries
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        valid
            .iter()
            .filter(|name| !guard.contains_key(name.as_str()))
            .cloned()
            .collect()
    };

    if !missing.is_empty() {
        let archive = cache.archive(http, paths).await?;
        let extracted = spawn_blocking(move || extract(&archive, &missing)).await??;
        let mut guard = cache
            .entries
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        for (name, bytes) in extracted {
            guard.insert(name, bytes);
        }
    }

    let guard = cache
        .entries
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut pairs = Vec::with_capacity(valid.len());
    for name in &valid {
        if let Some(Some(bytes)) = guard.get(name.as_str()) {
            pairs.push((name.as_str(), bytes.as_slice()));
        }
    }
    Ok(pack_bundle(&pairs))
}

pub async fn font_layout(http: &Client, paths: &Paths, cache: &TextureCache) -> Result<String> {
    Ok(cache
        .font
        .get_or_try_init(|| async {
            let archive = cache.archive(http, paths).await?;
            spawn_blocking(move || -> Result<String> {
                let mut guard = archive
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                let entry = guard.by_name(FONT_LAYOUT)?;
                let mut text = String::new();
                entry.take(FONT_LAYOUT_LIMIT).read_to_string(&mut text)?;
                Ok(text)
            })
            .await?
        })
        .await?
        .clone())
}

fn extract(
    archive: &Mutex<ZipArchive<BufReader<File>>>,
    names: &[String],
) -> Result<Vec<(String, Option<Vec<u8>>)>> {
    let mut guard = archive
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut found = Vec::with_capacity(names.len());
    for name in names {
        let Ok(mut entry) = guard.by_name(&format!("{TEXTURE_ROOT}/{name}.png")) else {
            found.push((name.clone(), None));
            continue;
        };
        let mut bytes = Vec::with_capacity(entry.size() as usize);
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
    let mut out = Vec::with_capacity(capacity);
    for (name, bytes) in items {
        out.extend_from_slice(&(name.len() as u32).to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(bytes);
    }
    out
}

fn is_texture_name(name: &str) -> bool {
    !name.is_empty()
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
    let parsed = Url::parse(url).map_err(|_| Error::InvalidTextureSource(url.to_owned()))?;
    if parsed.scheme() != "https" || parsed.host_str() != Some(SKIN_HOST) {
        return Err(Error::InvalidTextureSource(url.to_owned()));
    }
    if let Some(cached) = cache
        .skins
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(url)
        .cloned()
    {
        return Ok(cached);
    }
    let key = hex::encode(Sha1::digest(url.as_bytes()));
    let disk_path = paths.skin_cache(&key);
    if let Ok(bytes) = tokio::fs::read(&disk_path).await
        && !bytes.is_empty()
    {
        cache
            .skins
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(url.to_owned(), bytes.clone());
        return Ok(bytes);
    }
    let bytes = http
        .get(parsed)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?
        .to_vec();
    let _ = download::write_atomic(&disk_path, &bytes).await;
    cache
        .skins
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(url.to_owned(), bytes.clone());
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texture_names_cannot_leave_the_texture_root() {
        assert!(is_texture_name("block/dirt"));
        assert!(!is_texture_name("../secret"));
        assert!(!is_texture_name("block/Dirt.png"));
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

    #[tokio::test]
    async fn skins_only_come_from_the_official_host() {
        let http = Client::new();
        let paths = Paths::new(std::env::temp_dir().join("vendetta-skin-test"));
        let cache = TextureCache::new();
        assert!(
            skin(&http, &paths, &cache, "https://evil.example/a.png")
                .await
                .is_err()
        );
        assert!(
            skin(&http, &paths, &cache, "http://textures.minecraft.net/a")
                .await
                .is_err()
        );
    }
}
