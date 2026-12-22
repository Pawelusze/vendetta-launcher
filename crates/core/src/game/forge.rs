use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;

use reqwest::Client;
use serde::Deserialize;
use serde::de::IgnoredAny;
use tokio::fs;
use tokio::process::Command;
use tokio::task::spawn_blocking;
use zip::ZipArchive;

use super::download::{self, Item};
use super::loader::{Loader, LoaderKind};
use super::meta::{Library, LoaderProfile, maven_path};
use crate::error::{Error, Result};
use crate::paths::Paths;

const FORGE_MAVEN: &str = "https://maven.minecraftforge.net/net/minecraftforge/forge";
const NEOFORGE_MAVEN: &str = "https://maven.neoforged.net/releases/net/neoforged";
const CLIENT_SIDE: &str = "client";
const COMPLETION_MARKER: &str = ".processed";
const ZIP_BUFFER: usize = 64 * 1024;

#[derive(Deserialize)]
struct InstallProfile {
    install: Option<IgnoredAny>,
    #[serde(default)]
    data: HashMap<String, SidedValue>,
    #[serde(default)]
    processors: Vec<Processor>,
    #[serde(default)]
    libraries: Vec<Library>,
    json: Option<String>,
}

#[derive(Deserialize)]
struct SidedValue {
    client: String,
}

#[derive(Deserialize)]
struct Processor {
    sides: Option<Vec<String>>,
    jar: String,
    #[serde(default)]
    classpath: Vec<String>,
    #[serde(default)]
    args: Vec<String>,
}

pub struct ForgeInstaller {
    pub profile_id: String,
    pub version_json: Vec<u8>,
    jar: PathBuf,
    install: InstallProfile,
    version_libraries: Vec<Library>,
}

pub async fn fetch(
    http: &Client,
    paths: &Paths,
    game_version: &str,
    loader: &Loader,
) -> Result<ForgeInstaller> {
    let (url, relative) = installer_location(game_version, loader);
    let jar = paths.library(&relative);
    let pending = download::missing(vec![Item::new(url, jar.clone(), None, None)]).await?;
    if !pending.is_empty() {
        download::fetch_all(http, pending, |_, _| {})
            .await
            .map_err(|error| match error {
                Error::Network(source)
                    if source
                        .status()
                        .is_some_and(|status| status.is_client_error()) =>
                {
                    Error::LoaderUnavailable
                }
                other => other,
            })?;
    }
    spawn_blocking(move || read_installer(jar)).await?
}

fn installer_location(game_version: &str, loader: &Loader) -> (String, String) {
    let version = &loader.version;
    let (base, group, stem, full) = match loader.kind {
        LoaderKind::Neoforge if game_version == "1.20.1" => (
            format!("{NEOFORGE_MAVEN}/forge"),
            "net/neoforged/forge",
            "forge",
            format!("1.20.1-{version}"),
        ),
        LoaderKind::Neoforge => (
            format!("{NEOFORGE_MAVEN}/neoforge"),
            "net/neoforged/neoforge",
            "neoforge",
            version.clone(),
        ),
        _ => (
            FORGE_MAVEN.to_owned(),
            "net/minecraftforge/forge",
            "forge",
            format!("{game_version}-{version}"),
        ),
    };
    let file = format!("{full}/{stem}-{full}-installer.jar");
    (format!("{base}/{file}"), format!("{group}/{file}"))
}

fn read_installer(jar: PathBuf) -> Result<ForgeInstaller> {
    let mut archive = ZipArchive::new(BufReader::with_capacity(ZIP_BUFFER, File::open(&jar)?))?;
    let install: InstallProfile =
        serde_json::from_slice(&read_entry(&mut archive, "install_profile.json")?)?;
    if install.install.is_some() {
        return Err(Error::UnsupportedLoader("forge before 1.13".to_owned()));
    }
    let json_name = install.json.as_deref().unwrap_or("/version.json");
    let version_json = read_entry(&mut archive, json_name.trim_start_matches('/'))?;
    let profile: LoaderProfile = serde_json::from_slice(&version_json)?;
    Ok(ForgeInstaller {
        profile_id: profile.id,
        version_libraries: profile.libraries,
        version_json,
        jar,
        install,
    })
}

fn read_entry(archive: &mut ZipArchive<BufReader<File>>, name: &str) -> Result<Vec<u8>> {
    let mut contents = Vec::new();
    archive.by_name(name)?.read_to_end(&mut contents)?;
    Ok(contents)
}

impl ForgeInstaller {
    pub fn library_items(&self, paths: &Paths) -> Vec<Item> {
        self.install
            .libraries
            .iter()
            .filter_map(Library::artifact)
            .filter(|file| !file.url.is_empty())
            .map(|file| file.into_item(paths))
            .collect()
    }

    pub async fn run_processors(
        &self,
        paths: &Paths,
        java: &Path,
        client_jar: &Path,
        game_version: &str,
    ) -> Result<()> {
        let marker = paths.version_dir(&self.profile_id).join(COMPLETION_MARKER);
        if fs::try_exists(&marker).await? {
            return Ok(());
        }
        fs::create_dir_all(paths.version_dir(&self.profile_id)).await?;

        let work = paths.version_dir(&self.profile_id).join("installer-data");
        let variables = self
            .prepare_files(paths, client_jar, game_version, &work)
            .await?;

        for processor in self.client_processors() {
            let main_class = main_class(paths, &processor.jar).await?;
            let classpath = std::env::join_paths(
                std::iter::once(&processor.jar)
                    .chain(&processor.classpath)
                    .filter_map(|coordinate| Some(paths.library(&maven_path(coordinate)?))),
            )
            .map_err(io::Error::other)?;
            let arguments = processor
                .args
                .iter()
                .map(|argument| expand(argument, &variables, paths));
            let output = Command::new(java)
                .arg("-cp")
                .arg(classpath)
                .arg(main_class)
                .args(arguments)
                .stdin(Stdio::null())
                .kill_on_drop(true)
                .output()
                .await?;
            if !output.status.success() {
                return Err(Error::ProcessorFailed(tail(&output.stderr, &output.stdout)));
            }
        }

        fs::remove_dir_all(&work).await?;
        fs::write(marker, []).await?;
        Ok(())
    }

    fn client_processors(&self) -> impl Iterator<Item = &Processor> {
        self.install.processors.iter().filter(|processor| {
            processor
                .sides
                .as_ref()
                .is_none_or(|sides| sides.iter().any(|side| side == CLIENT_SIDE))
        })
    }

    async fn prepare_files(
        &self,
        paths: &Paths,
        client_jar: &Path,
        game_version: &str,
        work: &Path,
    ) -> Result<HashMap<String, String>> {
        let display = |path: &Path| path.display().to_string();
        let mut variables = HashMap::from([
            ("SIDE".to_owned(), CLIENT_SIDE.to_owned()),
            ("MINECRAFT_JAR".to_owned(), display(client_jar)),
            ("MINECRAFT_VERSION".to_owned(), game_version.to_owned()),
            (
                "ROOT".to_owned(),
                display(paths.libraries().parent().unwrap_or(work)),
            ),
            ("INSTALLER".to_owned(), display(&self.jar)),
            ("LIBRARY_DIR".to_owned(), display(&paths.libraries())),
        ]);

        let mut extractions = Vec::new();
        for (key, value) in &self.install.data {
            let resolved = literal(&value.client, paths).unwrap_or_else(|| {
                let name = value.client.trim_start_matches('/').to_owned();
                let destination = work.join(&name);
                let shown = display(&destination);
                extractions.push((name, destination));
                shown
            });
            variables.insert(key.clone(), resolved);
        }
        let bundled = self
            .install
            .libraries
            .iter()
            .chain(&self.version_libraries)
            .filter_map(Library::artifact)
            .filter(|file| file.url.is_empty())
            .map(|file| (format!("maven/{}", file.path), paths.library(&file.path)));
        extractions.extend(bundled);

        let jar = self.jar.clone();
        spawn_blocking(move || extract_entries(&jar, extractions)).await??;
        Ok(variables)
    }
}

fn literal(value: &str, paths: &Paths) -> Option<String> {
    if let Some(coordinate) = bracketed(value, '[', ']') {
        return maven_path(coordinate).map(|path| paths.library(&path).display().to_string());
    }
    if let Some(text) = bracketed(value, '\'', '\'') {
        return Some(text.to_owned());
    }
    if value.starts_with('/') {
        None
    } else {
        Some(value.to_owned())
    }
}

fn bracketed(value: &str, open: char, close: char) -> Option<&str> {
    value.strip_prefix(open)?.strip_suffix(close)
}

fn expand(argument: &str, variables: &HashMap<String, String>, paths: &Paths) -> String {
    if let Some(coordinate) = bracketed(argument, '[', ']')
        && let Some(path) = maven_path(coordinate)
    {
        return paths.library(&path).display().to_string();
    }
    if !argument.contains('{') {
        return argument.to_owned();
    }
    let mut output = String::with_capacity(argument.len());
    let mut rest = argument;
    while let Some(start) = rest.find('{') {
        let Some(end) = rest[start..].find('}') else {
            break;
        };
        output.push_str(&rest[..start]);
        let key = &rest[start + 1..start + end];
        match variables.get(key) {
            Some(value) => output.push_str(value),
            None => output.push_str(&rest[start..=start + end]),
        }
        rest = &rest[start + end + 1..];
    }
    output.push_str(rest);
    output
}

fn extract_entries(jar: &Path, entries: Vec<(String, PathBuf)>) -> Result<()> {
    let mut archive = ZipArchive::new(BufReader::with_capacity(ZIP_BUFFER, File::open(jar)?))?;
    let mut created_dirs = HashSet::new();
    for (name, destination) in entries {
        let Ok(mut entry) = archive.by_name(&name) else {
            continue;
        };
        if let Some(parent) = destination.parent()
            && created_dirs.insert(parent.to_path_buf())
        {
            std::fs::create_dir_all(parent)?;
        }
        let mut out = BufWriter::with_capacity(ZIP_BUFFER, File::create(destination)?);
        io::copy(&mut entry, &mut out)?;
        out.flush()?;
    }
    Ok(())
}

async fn main_class(paths: &Paths, coordinate: &str) -> Result<String> {
    let relative =
        maven_path(coordinate).ok_or_else(|| Error::ProcessorFailed(coordinate.to_owned()))?;
    let jar = paths.library(&relative);
    let coordinate = coordinate.to_owned();
    spawn_blocking(move || {
        let mut archive = ZipArchive::new(BufReader::with_capacity(ZIP_BUFFER, File::open(jar)?))?;
        let manifest = read_entry(&mut archive, "META-INF/MANIFEST.MF")?;
        String::from_utf8_lossy(&manifest)
            .lines()
            .find_map(|line| line.strip_prefix("Main-Class:"))
            .map(|name| name.trim().to_owned())
            .ok_or(Error::ProcessorFailed(coordinate))
    })
    .await?
}

fn tail(stderr: &[u8], stdout: &[u8]) -> String {
    let source = if stderr.is_empty() { stdout } else { stderr };
    let text = String::from_utf8_lossy(source);
    let lines: Vec<&str> = text.lines().rev().take(5).collect();
    lines.into_iter().rev().collect::<Vec<_>>().join(" | ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loader(kind: LoaderKind, version: &str) -> Loader {
        Loader {
            kind,
            version: version.to_owned(),
        }
    }

    #[test]
    fn installer_urls_follow_each_maven_layout() {
        let (neo, _) = installer_location("1.21.1", &loader(LoaderKind::Neoforge, "21.1.200"));
        assert!(neo.ends_with("/neoforge/21.1.200/neoforge-21.1.200-installer.jar"));
        let (legacy, _) = installer_location("1.20.1", &loader(LoaderKind::Neoforge, "47.1.106"));
        assert!(legacy.ends_with("/forge/1.20.1-47.1.106/forge-1.20.1-47.1.106-installer.jar"));
        let (forge, path) = installer_location("1.20.1", &loader(LoaderKind::Forge, "47.4.0"));
        assert!(forge.starts_with("https://maven.minecraftforge.net/"));
        assert_eq!(
            path,
            "net/minecraftforge/forge/1.20.1-47.4.0/forge-1.20.1-47.4.0-installer.jar"
        );
    }
}
