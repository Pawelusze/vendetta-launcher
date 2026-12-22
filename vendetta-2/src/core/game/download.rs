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

use crate::core::error::{Error, Result};

const CONCURRENCY: usize = 24;
const ATTEMPTS: u32 = 4;
const REPORT_INTERVAL: Duration = Duration::from_millis(100);
const WRITE_BUFFER: usize = 64 * 1024;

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

pub async fn missing(mut items: Vec<Item>) -> Result<Vec<Item>> {
    Ok(spawn_blocking(move || {
        items.sort_unstable_by(|a, b| a.path.cmp(&b.path));
        items.dedup_by(|a, b| a.path == b.path);
        items.retain(|item| {
            std::fs::metadata(&item.path).map_or(true, |meta| {
                item.size.is_some_and(|size| size != meta.len())
            })
        });
        items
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
    spawn_blocking(move || -> Result<()> {
        for dir in parents {
            std::fs::create_dir_all(dir)?;
        }
        Ok(())
    })
    .await??;

    let total: u64 = items.iter().filter_map(|item| item.size).sum();
    let done = AtomicU64::new(0);
    let done_ref = &done;
    let mut transfers = stream::iter(items)
        .map(|item: Item| fetch(http, item, done_ref))
        .buffer_unordered(CONCURRENCY);
    let mut ticker = interval(REPORT_INTERVAL);

    loop {
        tokio::select! {
            next = transfers.next() => match next {
                Some(outcome) => outcome?,
                None => break,
            },
            _ = ticker.tick() => {
                let current = done.load(Ordering::Relaxed);
                report(current, total.max(current));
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

async fn write_verified(
    http: &Client,
    item: &Item,
    done: &AtomicU64,
    written: &mut u64,
) -> Result<()> {
    let expected = match &item.sha1 {
        Some(hash) => hash.clone(),
        None => published_sha1(http, &item.url).await?,
    };
    let mut response = http.get(&item.url).send().await?.error_for_status()?;
    let part = part_path(&item.path);

    let mut leftover = Leftover(Some(part.clone()));
    let mut file = BufWriter::with_capacity(WRITE_BUFFER, fs::File::create(&part).await?);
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
        *written += chunk.len() as u64;
        done.fetch_add(chunk.len() as u64, Ordering::Relaxed);
    }
    file.flush().await?;
    drop(file);

    let strong_matches = match (strong, &item.sha512) {
        (Some(strong), Some(wanted)) => hex::encode(strong.finalize()) == *wanted,
        _ => true,
    };
    if hex::encode(hasher.finalize()) != expected || !strong_matches {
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
            let _ = std::fs::remove_file(path);
        }
    }
}

async fn published_sha1(http: &Client, url: &str) -> Result<String> {
    let sidecar = http
        .get(format!("{url}.sha1"))
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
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

pub async fn metadata_verified(
    http: &Client,
    url: &str,
    sha1: &str,
    path: &Path,
) -> Result<Vec<u8>> {
    if let Ok(cached) = fs::read(path).await
        && hex::encode(Sha1::digest(&cached)) == sha1
    {
        return Ok(cached);
    }
    let body = http
        .get(url)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    if hex::encode(Sha1::digest(&body)) != sha1 {
        return Err(Error::Checksum(url.to_owned()));
    }
    write_atomic(path, &body).await?;
    Ok(body.to_vec())
}

pub async fn metadata_latest(http: &Client, url: &str, path: &Path) -> Result<Vec<u8>> {
    let fetched = async {
        let body = http
            .get(url)
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        Ok::<_, reqwest::Error>(body)
    }
    .await;
    match fetched {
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
        let directory = std::env::temp_dir().join(format!("vendetta-atomic-{}", std::process::id()));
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
}
