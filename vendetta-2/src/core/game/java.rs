use std::collections::{HashMap, HashSet};
use std::env::consts;
use std::path::{Path, PathBuf};

use reqwest::Client;
use serde::Deserialize;

use super::download::{self, Item};
use super::meta::VersionMeta;
use crate::core::error::{Error, Result};
use crate::core::paths::Paths;

const RUNTIME_INDEX_URL: &str = "https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";
const RUNTIME_INDEX_TTL: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);
const LEGACY_COMPONENT: &str = "jre-legacy";
type RuntimeIndex = HashMap<String, HashMap<String, Vec<RuntimeRelease>>>;

#[derive(Deserialize)]
struct RuntimeRelease {
    manifest: ManifestRef,
}

#[derive(Deserialize)]
struct ManifestRef {
    sha1: String,
    url: String,
}

#[derive(Deserialize)]
struct RuntimeManifest {
    files: HashMap<String, RuntimeFile>,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum RuntimeFile {
    Directory,
    File {
        #[serde(default)]
        executable: bool,
        downloads: RuntimeDownloads,
    },
    Link {
        target: String,
    },
}

#[derive(Deserialize)]
struct RuntimeDownloads {
    raw: RawDownload,
}

#[derive(Deserialize)]
struct RawDownload {
    sha1: String,
    size: u64,
    url: String,
}

pub struct Runtime {
    pub executable: PathBuf,
    pub files: Vec<Item>,
    pub links: Vec<(PathBuf, String)>,
}

pub async fn resolve(http: &Client, paths: &Paths, meta: &VersionMeta) -> Result<Runtime> {
    let component = meta
        .java_version
        .as_ref()
        .map_or(LEGACY_COMPONENT, |java| java.component.as_str());
    let platform = runtime_platform(meta, consts::OS, consts::ARCH)
        .ok_or_else(|| Error::NoJavaRuntime(component.to_owned()))?;

    let index: RuntimeIndex = serde_json::from_slice(
        &download::metadata_fresh(
            http,
            RUNTIME_INDEX_URL,
            &paths.runtime_index(),
            RUNTIME_INDEX_TTL,
        )
        .await?,
    )?;

    let release = index
        .get(platform)
        .and_then(|components| components.get(component))
        .and_then(|releases| releases.first())
        .ok_or_else(|| Error::NoJavaRuntime(component.to_owned()))?;

    let manifest: RuntimeManifest = serde_json::from_slice(
        &download::metadata_verified(
            http,
            &release.manifest.url,
            &release.manifest.sha1,
            &paths.runtime_manifest(component, platform),
        )
        .await?,
    )?;

    let root = paths.runtime_dir(component, platform);
    let mut files = Vec::with_capacity(manifest.files.len());
    let mut links = Vec::new();
    for (relative, entry) in manifest.files {
        match entry {
            RuntimeFile::Directory => {}
            RuntimeFile::File {
                executable,
                downloads,
            } => files.push(Item {
                url: downloads.raw.url,
                path: root.join(relative),
                sha1: Some(downloads.raw.sha1),
                size: Some(downloads.raw.size),
                sha512: None,
                executable,
            }),
            RuntimeFile::Link { target } => links.push((root.join(relative), target)),
        }
    }

    Ok(Runtime {
        executable: java_binary(&root),
        files,
        links,
    })
}

fn runtime_platform(meta: &VersionMeta, os: &str, arch: &str) -> Option<&'static str> {
    let ships_natives = |marker: &str| {
        meta.libraries
            .iter()
            .any(|library| library.name.contains(marker))
    };
    match (os, arch) {
        ("macos", "aarch64") if ships_natives("natives-macos-arm64") => Some("mac-os-arm64"),
        ("macos", _) => Some("mac-os"),
        ("windows", "aarch64") if ships_natives("natives-windows-arm64") => Some("windows-arm64"),
        ("windows", _) => Some("windows-x64"),
        ("linux", "x86_64") => Some("linux"),
        _ => None,
    }
}

fn java_binary(root: &Path) -> PathBuf {
    match consts::OS {
        "macos" => root.join("jre.bundle/Contents/Home/bin/java"),
        "windows" => root.join("bin/javaw.exe"),
        _ => root.join("bin/java"),
    }
}

#[cfg(unix)]
pub fn create_links(links: &[(PathBuf, String)]) -> Result<()> {
    let mut created_dirs = HashSet::new();
    for (path, target) in links {
        if path.symlink_metadata().is_ok() {
            continue;
        }
        if let Some(parent) = path.parent()
            && created_dirs.insert(parent.to_path_buf())
        {
            std::fs::create_dir_all(parent)?;
        }
        std::os::unix::fs::symlink(target, path)?;
    }
    Ok(())
}

#[cfg(not(unix))]
pub fn create_links(_links: &[(PathBuf, String)]) -> Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta(library: &str) -> VersionMeta {
        serde_json::from_value(serde_json::json!({
            "id": "x", "type": "release", "mainClass": "m", "assets": "a",
            "assetIndex": {"id": "a", "sha1": "s", "url": "u"},
            "downloads": {"client": {"sha1": "s", "size": 1, "url": "u"}},
            "libraries": [{"name": library}],
        }))
        .unwrap()
    }

    #[test]
    fn apple_silicon_uses_arm_runtime_only_with_arm_natives() {
        let modern = meta("org.lwjgl:lwjgl:3.3.3:natives-macos-arm64");
        let legacy = meta("org.lwjgl:lwjgl:3.2.2:natives-macos");
        assert_eq!(
            runtime_platform(&modern, "macos", "aarch64"),
            Some("mac-os-arm64")
        );
        assert_eq!(
            runtime_platform(&legacy, "macos", "aarch64"),
            Some("mac-os")
        );
    }

    #[test]
    fn unsupported_platform_has_no_runtime() {
        assert_eq!(runtime_platform(&meta("x"), "linux", "aarch64"), None);
    }
}
