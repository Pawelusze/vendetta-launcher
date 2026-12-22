use std::borrow::Cow;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use futures_util::{StreamExt, stream};
use reqwest::{Client, StatusCode};
use sha1::{Digest, Sha1};
use sha2::Sha512;
use tokio::fs;
use tokio::io::{AsyncWriteExt, BufWriter};
use tokio::task::spawn_blocking;
use tokio::time::{interval, sleep};

use crate::error::{Error, Result};

const CONCURRENCY: usize = 32;
const ATTEMPTS: u32 = 4;
const REPORT_INTERVAL: Duration = Duration::from_millis(100);
const WRITE_BUFFER: usize = 256 * 1024;
const MEMORY_VERIFY_LIMIT: u64 = 256 * 1024;
const ASYNC_HASH_THRESHOLD: usize = 64 * 1024;

static NEXT_PART: AtomicU64 = AtomicU64::new(0);

#[derive(Debug)]
pub struct Item {
    pub url: String,
    pub path: PathBuf,
    pub sha1: Option<String>,
    pub sha512: Option<String>,
    pub size: Option<u64>,
    pub executable: bool,
}

impl Item {
    pub fn new(url: String, path: PathBuf, sha1: Option<String>, size: Option<u64>) -> Self {
        Self {
            url,
            path,
            sha1,
            sha512: None,
            size,
            executable: false,
        }
    }
}

pub async fn missing(mut items: Vec<Item>) -> Result<Vec<Item>> {
    Ok(spawn_blocking(move || {
        items.sort_unstable_by(|a, b| a.path.cmp(&b.path));
        items.dedup_by(|a, b| a.path == b.path);
        let is_missing = |item: &Item| {
            std::fs::metadata(&item.path).map_or(true, |meta| {
                item.size.is_some_and(|size| size != meta.len())
            })
        };
        if items.len() < 256 {
            items.retain(is_missing);
            return items;
        }
        let threads = std::thread::available_parallelism()
            .map_or(1, usize::from)
            .min(4);
        let chunk = items.len().div_ceil(threads);
        let flags: Vec<bool> = std::thread::scope(|scope| {
            let handles: Vec<_> = items
                .chunks(chunk)
                .map(|slice| scope.spawn(move || slice.iter().map(is_missing).collect::<Vec<_>>()))
                .collect();
            handles
                .into_iter()
                .flat_map(|h| h.join().unwrap_or_default())
                .collect()
        });
        items
            .into_iter()
            .zip(flags)
            .filter_map(|(item, keep)| keep.then_some(item))
            .collect()
    })
    .await?)
}

pub async fn fetch_all(
    http: &Client,
    items: Vec<Item>,
    mut report: impl FnMut(u64, u64),
) -> Result<()> {
    let parents: HashSet<PathBuf> = items
        .iter()
        .filter_map(|item| item.path.parent().map(Path::to_path_buf))
        .collect();
    if !parents.is_empty() {
        spawn_blocking(move || -> Result<()> {
            for dir in parents {
                std::fs::create_dir_all(dir)?;
            }
            Ok(())
        })
        .await??;
    }

    let total: u64 = items.iter().filter_map(|item| item.size).sum();
    let done = AtomicU64::new(0);
    let done_ref = &done;
    let mut transfers = stream::iter(items)
        .map(|item: Item| fetch(http, item, done_ref))
        .buffer_unordered(CONCURRENCY);
    let mut ticker = interval(REPORT_INTERVAL);
    let mut last_reported = u64::MAX;

    loop {
        tokio::select! {
            next = transfers.next() => match next {
                Some(outcome) => outcome?,
                None => break,
            },
            _ = ticker.tick() => {
                let current = done.load(Ordering::Relaxed);
                if current != last_reported {
                    last_reported = current;
                    report(current, total.max(current));
                }
            }
        }
    }
    let finished = done.load(Ordering::Relaxed).max(total);
    report(finished, finished);
    Ok(())
}

async fn fetch(http: &Client, item: Item, done: &AtomicU64) -> Result<()> {
    let mut attempt = 1;
    loop {
        let mut written = 0;
        match write_verified(http, &item, done, &mut written).await {
            Ok(()) => return Ok(()),
            Err(error) if attempt < ATTEMPTS && is_transient(&error) => {
                done.fetch_sub(written, Ordering::Relaxed);
                sleep(Duration::from_millis(250 << attempt)).await;
                attempt += 1;
            }
            Err(error) => return Err(error),
        }
    }
}

fn is_transient(error: &Error) -> bool {
    match error {
        Error::Network(source) => source.status().is_none_or(|status| {
            status.is_server_error() || status == StatusCode::TOO_MANY_REQUESTS
        }),
        Error::Checksum(_) => true,
        _ => false,
    }
}

fn digest_matches<const N: usize>(actual: &[u8], expected_hex: &str) -> bool {
    let mut expected = [0u8; N];
    hex::decode_to_slice(expected_hex, &mut expected).is_ok() && actual == expected
}

async fn write_verified(
    http: &Client,
    item: &Item,
    done: &AtomicU64,
    written: &mut u64,
) -> Result<()> {
    let (expected, mut response): (Cow<'_, str>, reqwest::Response) = match &item.sha1 {
        Some(hash) => (Cow::Borrowed(hash.as_str()), get(http, &item.url).await?),
        None => {
            let (hash, response) = tokio::try_join!(published_sha1(http, &item.url), async {
                Ok::<_, Error>(get(http, &item.url).await?)
            },)?;
            (Cow::Owned(hash), response)
        }
    };

    // Small assets (<= 256 KB) verify in memory and commit in one blocking write+rename.
    if let Some(size) = item.size.filter(|size| *size <= MEMORY_VERIFY_LIMIT) {
        let mut buffer = Vec::with_capacity(usize::try_from(size).unwrap_or(0));
        let mut hasher = Sha1::new();
        let mut strong = item.sha512.as_ref().map(|_| Sha512::new());
        while let Some(chunk) = response.chunk().await? {
            let next_len = buffer.len() as u64 + chunk.len() as u64;
            if next_len > size {
                return Err(Error::Checksum(item.url.clone()));
            }
            hasher.update(&chunk);
            if let Some(strong) = &mut strong {
                strong.update(&chunk);
            }
            buffer.extend_from_slice(&chunk);
            let added = chunk.len() as u64;
            *written += added;
            done.fetch_add(added, Ordering::Relaxed);
        }
        let strong_matches = match (strong, &item.sha512) {
            (Some(strong), Some(wanted)) => digest_matches::<64>(&strong.finalize(), wanted),
            _ => true,
        };
        if !digest_matches::<20>(&hasher.finalize(), &expected) || !strong_matches {
            return Err(Error::Checksum(item.url.clone()));
        }
        let target = item.path.clone();
        let part = part_path(&target);
        let executable = item.executable;
        spawn_blocking(move || -> Result<()> {
            std::fs::write(&part, &buffer)?;
            if executable {
                mark_executable_sync(&part)?;
            }
            if let Err(error) = std::fs::rename(&part, &target) {
                let _ = std::fs::remove_file(&part);
                return Err(error.into());
            }
            Ok(())
        })
        .await??;
        return Ok(());
    }

    let part = part_path(&item.path);
    let mut leftover = Leftover(Some(part.clone()));
    let buf_size = item.size.map_or(WRITE_BUFFER, |size| {
        usize::try_from(size)
            .unwrap_or(WRITE_BUFFER)
            .clamp(4096, WRITE_BUFFER)
    });
    let mut file = BufWriter::with_capacity(buf_size, fs::File::create(&part).await?);
    let mut hasher = Sha1::new();
    let mut strong = item.sha512.as_ref().map(|_| Sha512::new());
    let mut received = 0;
    while let Some(chunk) = response.chunk().await? {
        received += chunk.len() as u64;
        if item.size.is_some_and(|size| received > size) {
            return Err(Error::Checksum(item.url.clone()));
        }
        hasher.update(&chunk);
        if let Some(strong) = &mut strong {
            strong.update(&chunk);
        }
        file.write_all(&chunk).await?;
        let added = chunk.len() as u64;
        *written += added;
        done.fetch_add(added, Ordering::Relaxed);
    }
    file.flush().await?;
    drop(file);

    let strong_matches = match (strong, &item.sha512) {
        (Some(strong), Some(wanted)) => digest_matches::<64>(&strong.finalize(), wanted),
        _ => true,
    };
    if !digest_matches::<20>(&hasher.finalize(), &expected) || !strong_matches {
        if let Some(path) = leftover.0.take() {
            let _ = fs::remove_file(path).await;
        }
        return Err(Error::Checksum(item.url.clone()));
    }
    if item.executable {
        mark_executable(&part).await?;
    }
    fs::rename(&part, &item.path).await?;
    leftover.0 = None;
    Ok(())
}

struct Leftover(Option<PathBuf>);

impl Drop for Leftover {
    fn drop(&mut self) {
        if let Some(path) = self.0.take() {
            if let Ok(handle) = tokio::runtime::Handle::try_current() {
                handle.spawn_blocking(move || {
                    let _ = std::fs::remove_file(path);
                });
            } else {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

async fn get(http: &Client, url: &str) -> reqwest::Result<reqwest::Response> {
    http.get(url).send().await?.error_for_status()
}

async fn published_sha1(http: &Client, url: &str) -> Result<String> {
    let sidecar = get(http, &format!("{url}.sha1")).await?.text().await?;
    sidecar
        .split_whitespace()
        .next()
        .map(str::to_owned)
        .ok_or_else(|| Error::Checksum(url.to_owned()))
}

#[cfg(unix)]
async fn mark_executable(path: &Path) -> Result<()> {
    use std::fs::Permissions;
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, Permissions::from_mode(0o755)).await?;
    Ok(())
}

#[cfg(not(unix))]
async fn mark_executable(_path: &Path) -> Result<()> {
    Ok(())
}

#[cfg(unix)]
fn mark_executable_sync(path: &Path) -> Result<()> {
    use std::fs::Permissions;
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, Permissions::from_mode(0o755))?;
    Ok(())
}

#[cfg(not(unix))]
fn mark_executable_sync(_path: &Path) -> Result<()> {
    Ok(())
}

async fn sha1_matches(bytes: Vec<u8>, expected: String) -> Result<(Vec<u8>, bool)> {
    if bytes.len() <= ASYNC_HASH_THRESHOLD {
        let ok = digest_matches::<20>(&Sha1::digest(&bytes), &expected);
        return Ok((bytes, ok));
    }
    Ok(spawn_blocking(move || {
        let ok = digest_matches::<20>(&Sha1::digest(&bytes), &expected);
        (bytes, ok)
    })
    .await?)
}

pub async fn metadata_verified(
    http: &Client,
    url: &str,
    sha1: &str,
    path: &Path,
) -> Result<Vec<u8>> {
    if let Ok(cached) = fs::read(path).await {
        let (cached, matched) = sha1_matches(cached, sha1.to_owned()).await?;
        if matched {
            return Ok(cached);
        }
    }
    let body = get(http, url).await?.bytes().await?.to_vec();
    let (body, matched) = sha1_matches(body, sha1.to_owned()).await?;
    if !matched {
        return Err(Error::Checksum(url.to_owned()));
    }
    write_atomic(path, &body).await?;
    Ok(body)
}

pub async fn metadata_latest(http: &Client, url: &str, path: &Path) -> Result<Vec<u8>> {
    match async { get(http, url).await?.bytes().await }.await {
        Ok(body) => {
            write_atomic(path, &body).await?;
            Ok(body.to_vec())
        }
        Err(error) => fs::read(path).await.map_err(|_| error.into()),
    }
}

pub async fn metadata_fresh(
    http: &Client,
    url: &str,
    path: &Path,
    max_age: Duration,
) -> Result<Vec<u8>> {
    let recent = fs::metadata(path)
        .await
        .ok()
        .and_then(|meta| meta.modified().ok())
        .and_then(|modified| modified.elapsed().ok())
        .is_some_and(|age| age < max_age);
    if recent && let Ok(cached) = fs::read(path).await {
        return Ok(cached);
    }
    metadata_latest(http, url, path).await
}

pub async fn write_atomic(path: &Path, contents: &[u8]) -> Result<()> {
    ensure_parent(path).await?;
    let part = part_path(path);
    fs::write(&part, contents).await?;
    fs::rename(&part, path).await?;
    Ok(())
}

async fn ensure_parent(path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).await?;
    }
    Ok(())
}

fn part_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(format!(
        ".{}.part",
        NEXT_PART.fetch_add(1, Ordering::Relaxed)
    ));
    PathBuf::from(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(flavor = "multi_thread")]
    async fn concurrent_writers_to_one_path_do_not_collide() {
        let directory = std::env::temp_dir().join(format!("cobble-atomic-{}", std::process::id()));
        let target = directory.join("manifest.json");
        let writers = (0..32).map(|index| {
            let path = target.clone();
            tokio::spawn(async move { write_atomic(&path, format!("{index}").as_bytes()).await })
        });
        for writer in futures_util::future::join_all(writers).await {
            writer.unwrap().unwrap();
        }
        assert!(target.is_file());
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn digest_matches_compares_raw_bytes_case_insensitively() {
        let digest = Sha1::digest(b"vendetta");
        let lower = hex::encode(digest);
        let upper = lower.to_ascii_uppercase();
        assert!(digest_matches::<20>(&digest, &lower));
        assert!(digest_matches::<20>(&digest, &upper));
        assert!(!digest_matches::<20>(&digest, "not-hex"));
    }
}
