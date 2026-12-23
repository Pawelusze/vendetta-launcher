use std::collections::HashMap;
use std::env::consts;
use std::path::{Path, PathBuf};
use std::time::Duration;

use reqwest::Client;
use serde::Deserialize;

use super::download::{self, Item};
use super::meta::VersionMeta;
use crate::error::{Error, Result};
use crate::paths::Paths;

const RUNTIME_INDEX_URL: &str = "https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";
const RUNTIME_INDEX_TTL: Duration = Duration::from_secs(24 * 60 * 60);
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetectedJava {
    pub path: PathBuf,
    pub label: String,
}

pub fn detect_installed(paths: &Paths) -> Vec<DetectedJava> {
    let mut found = Vec::new();
    let mut seen = std::collections::HashSet::new();

    let mut push = |exe: PathBuf, label: String| {
        if !exe.is_file() {
            return;
        }
        let canon = std::fs::canonicalize(&exe).unwrap_or_else(|_| exe.clone());
        if seen.insert(canon) {
            found.push(DetectedJava { path: exe, label });
        }
    };

    // Vendetta-managed runtimes
    if let Ok(entries) = std::fs::read_dir(paths.root().join("runtimes")) {
        for comp in entries.flatten() {
            let comp_name = comp.file_name().to_string_lossy().into_owned();
            if let Ok(plats) = std::fs::read_dir(comp.path()) {
                for plat in plats.flatten() {
                    let exe = java_binary(&plat.path());
                    push(exe, format!("Vendetta · {comp_name}"));
                }
            }
        }
    }

    // macOS system & user JVMs
    #[cfg(target_os = "macos")]
    {
        let mut jvm_roots = vec![PathBuf::from("/Library/Java/JavaVirtualMachines")];
        if let Some(home) = std::env::var_os("HOME") {
            jvm_roots.push(PathBuf::from(home).join("Library/Java/JavaVirtualMachines"));
        }
        for root in jvm_roots {
            if let Ok(entries) = std::fs::read_dir(root) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    let label = name.trim_end_matches(".jdk").to_owned();
                    let exe = entry.path().join("Contents/Home/bin/java");
                    push(exe, label);
                }
            }
        }
        for brew_root in ["/opt/homebrew/opt", "/usr/local/opt"] {
            if let Ok(entries) = std::fs::read_dir(brew_root) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if name.starts_with("openjdk") {
                        let exe = entry
                            .path()
                            .join("libexec/openjdk.jdk/Contents/Home/bin/java");
                        push(exe, format!("Homebrew · {name}"));
                    }
                }
            }
        }
    }

    #[cfg(target_os = "linux")]
    if let Ok(entries) = std::fs::read_dir("/usr/lib/jvm") {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            push(entry.path().join("bin/java"), name);
        }
    }

    #[cfg(windows)]
    if let Some(programs) = std::env::var_os("ProgramFiles") {
        for vendor in ["Java", "Eclipse Adoptium", "Microsoft", "Zulu", "BellSoft"] {
            let Ok(entries) = std::fs::read_dir(PathBuf::from(&programs).join(vendor)) else {
                continue;
            };
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                push(entry.path().join("bin/javaw.exe"), name);
            }
        }
    }

    found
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
                executable,
                ..Item::new(
                    downloads.raw.url,
                    root.join(relative),
                    Some(downloads.raw.sha1),
                    Some(downloads.raw.size),
                )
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
    for (path, target) in links {
        if path.symlink_metadata().is_ok() {
            continue;
        }
        if let Some(parent) = path.parent() {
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
    fn arm_runtime_needs_arm_natives() {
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
        assert_eq!(runtime_platform(&modern, "linux", "aarch64"), None);
    }
}
