use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::download::Item;
use crate::paths::Paths;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionManifest {
    pub latest: Latest,
    pub versions: Vec<ManifestEntry>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Latest {
    pub release: String,
    pub snapshot: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ManifestEntry {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub url: String,
    pub sha1: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Artifact {
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
    pub url: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionMeta {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub main_class: String,
    pub assets: String,
    pub asset_index: AssetIndexRef,
    pub downloads: VersionDownloads,
    pub libraries: Vec<Library>,
    pub java_version: Option<JavaVersion>,
    pub arguments: Option<Arguments>,
    pub minecraft_arguments: Option<String>,
    pub logging: Option<Logging>,
}

#[derive(Debug, Deserialize)]
pub struct VersionDownloads {
    pub client: Artifact,
}

#[derive(Debug, Deserialize)]
pub struct AssetIndexRef {
    pub id: String,
    pub sha1: String,
    pub url: String,
}

#[derive(Debug, Deserialize)]
pub struct JavaVersion {
    pub component: String,
}

#[derive(Debug, Deserialize)]
pub struct Arguments {
    #[serde(default)]
    pub game: Vec<Argument>,
    #[serde(default)]
    pub jvm: Vec<Argument>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum Argument {
    Plain(String),
    Conditional {
        rules: Vec<Rule>,
        value: ArgumentValue,
    },
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum ArgumentValue {
    One(String),
    Many(Vec<String>),
}

#[derive(Debug, Deserialize)]
pub struct Logging {
    pub client: Option<LoggingClient>,
}

#[derive(Debug, Deserialize)]
pub struct LoggingClient {
    pub argument: String,
    pub file: LoggingFile,
}

#[derive(Debug, Deserialize)]
pub struct LoggingFile {
    pub id: String,
    pub sha1: String,
    pub size: u64,
    pub url: String,
}

#[derive(Debug, Deserialize)]
pub struct Library {
    pub name: String,
    pub downloads: Option<LibraryDownloads>,
    #[serde(default)]
    pub rules: Vec<Rule>,
    pub natives: Option<HashMap<String, String>>,
    pub extract: Option<Extract>,
    pub url: Option<String>,
    pub sha1: Option<String>,
    pub size: Option<u64>,
}

impl Library {
    pub fn artifact(&self) -> Option<LibraryFile> {
        if let Some(downloads) = &self.downloads {
            let artifact = downloads.artifact.as_ref()?;
            return Some(LibraryFile {
                path: artifact.path.clone()?,
                url: artifact.url.clone(),
                sha1: artifact.sha1.clone(),
                size: artifact.size,
            });
        }
        let base = self.url.as_deref()?;
        let path = maven_path(&self.name)?;
        Some(LibraryFile {
            url: format!("{}/{path}", base.trim_end_matches('/')),
            path,
            sha1: self.sha1.clone(),
            size: self.size,
        })
    }

    fn identity(&self) -> String {
        let (coordinate, _) = self.name.split_once('@').unwrap_or((&self.name, ""));
        let mut parts = coordinate.split(':');
        let group = parts.next().unwrap_or_default();
        let artifact = parts.next().unwrap_or_default();
        let classifier = parts.nth(1).unwrap_or_default();
        format!("{group}:{artifact}:{classifier}")
    }
}

pub struct LibraryFile {
    pub path: String,
    pub url: String,
    pub sha1: Option<String>,
    pub size: Option<u64>,
}

impl LibraryFile {
    pub fn into_item(self, paths: &Paths) -> Item {
        Item::new(self.url, paths.library(&self.path), self.sha1, self.size)
    }
}

pub fn maven_path(coordinate: &str) -> Option<String> {
    let (coordinate, extension) = coordinate.split_once('@').unwrap_or((coordinate, "jar"));
    let mut parts = coordinate.split(':');
    let group = parts.next()?.replace('.', "/");
    let artifact = parts.next()?;
    let version = parts.next()?;
    let suffix = parts
        .next()
        .map(|value| format!("-{value}"))
        .unwrap_or_default();
    Some(format!(
        "{group}/{artifact}/{version}/{artifact}-{version}{suffix}.{extension}"
    ))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoaderProfile {
    pub id: String,
    pub main_class: String,
    pub arguments: Option<Arguments>,
    pub minecraft_arguments: Option<String>,
    #[serde(default)]
    pub libraries: Vec<Library>,
}

const LWJGL_GROUP: &str = "org.lwjgl:";
const MAVEN_CENTRAL: &str = "https://repo1.maven.org/maven2";

impl VersionMeta {
    pub fn lwjgl(&self) -> Option<&str> {
        self.libraries
            .iter()
            .find_map(|library| library.name.strip_prefix("org.lwjgl:lwjgl:"))
            .and_then(|rest| rest.split(':').next())
    }

    pub fn override_lwjgl(&mut self, version: &str) {
        for library in &mut self.libraries {
            let Some(rest) = library.name.strip_prefix(LWJGL_GROUP) else {
                continue;
            };
            let mut parts = rest.splitn(3, ':');
            let (Some(artifact), Some(_), classifier) = (parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            let name = match classifier {
                Some(classifier) => format!("{LWJGL_GROUP}{artifact}:{version}:{classifier}"),
                None => format!("{LWJGL_GROUP}{artifact}:{version}"),
            };
            let Some(path) = maven_path(&name) else {
                continue;
            };
            if let Some(file) = library
                .downloads
                .as_mut()
                .and_then(|downloads| downloads.artifact.as_mut())
            {
                file.url = format!("{MAVEN_CENTRAL}/{path}");
                file.path = Some(path);
                file.sha1 = None;
                file.size = None;
            }
            library.name = name;
        }
    }

    pub fn apply(&mut self, profile: LoaderProfile) {
        self.main_class = profile.main_class;
        if let Some(legacy) = profile.minecraft_arguments {
            self.minecraft_arguments = Some(legacy);
        }
        match (&mut self.arguments, profile.arguments) {
            (Some(base), Some(extra)) => {
                base.jvm.extend(extra.jvm);
                base.game.extend(extra.game);
            }
            (base @ None, Some(extra)) if self.minecraft_arguments.is_none() => {
                *base = Some(extra);
            }
            _ => {}
        }
        let replaced: HashSet<String> = profile.libraries.iter().map(Library::identity).collect();
        self.libraries
            .retain(|library| !replaced.contains(&library.identity()));
        self.libraries.splice(0..0, profile.libraries);
    }
}

#[derive(Debug, Deserialize)]
pub struct LibraryDownloads {
    pub artifact: Option<Artifact>,
    pub classifiers: Option<HashMap<String, Artifact>>,
}

#[derive(Debug, Deserialize)]
pub struct Extract {
    #[serde(default)]
    pub exclude: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct Rule {
    pub action: RuleAction,
    pub os: Option<OsRule>,
    pub features: Option<HashMap<String, bool>>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum RuleAction {
    Allow,
    Disallow,
}

#[derive(Debug, Deserialize)]
pub struct OsRule {
    pub name: Option<String>,
    pub arch: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct AssetIndex {
    pub objects: HashMap<String, AssetObject>,
    #[serde(default)]
    pub r#virtual: bool,
    #[serde(default)]
    pub map_to_resources: bool,
}

#[derive(Debug, Deserialize)]
pub struct AssetObject {
    pub hash: String,
    pub size: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lwjgl_override_rewrites_every_module() {
        let mut meta: VersionMeta = serde_json::from_value(serde_json::json!({
            "id": "1.21.1", "type": "release", "mainClass": "m", "assets": "a",
            "assetIndex": {"id": "a", "sha1": "s", "url": "u"},
            "downloads": {"client": {"sha1": "s", "size": 1, "url": "u"}},
            "libraries": [
                {"name": "org.lwjgl:lwjgl:3.3.3", "downloads": {"artifact": {"path": "old", "sha1": "x", "size": 1, "url": "old"}}},
                {"name": "org.lwjgl:lwjgl-glfw:3.3.3:natives-macos-arm64", "downloads": {"artifact": {"path": "old", "sha1": "x", "size": 1, "url": "old"}}},
                {"name": "kept:lib:1"},
            ],
        }))
        .unwrap();
        assert_eq!(meta.lwjgl(), Some("3.3.3"));
        meta.override_lwjgl("3.3.6");
        assert_eq!(meta.lwjgl(), Some("3.3.6"));
        let native = meta.libraries[1].artifact().unwrap();
        assert_eq!(
            native.path,
            "org/lwjgl/lwjgl-glfw/3.3.6/lwjgl-glfw-3.3.6-natives-macos-arm64.jar"
        );
        assert_eq!(native.url, format!("{MAVEN_CENTRAL}/{}", native.path));
        assert!(native.sha1.is_none());
        assert_eq!(meta.libraries[2].name, "kept:lib:1");
    }

    #[test]
    fn maven_path_handles_classifier_and_extension() {
        assert_eq!(
            maven_path("net.fabricmc:fabric-loader:0.16.10").as_deref(),
            Some("net/fabricmc/fabric-loader/0.16.10/fabric-loader-0.16.10.jar")
        );
        assert_eq!(
            maven_path("net.neoforged:neoform:1.21.1-2024:mappings@txt").as_deref(),
            Some("net/neoforged/neoform/1.21.1-2024/neoform-1.21.1-2024-mappings.txt")
        );
    }

    #[test]
    fn loader_profile_overrides_matching_libraries_and_extends_arguments() {
        let mut base: VersionMeta = serde_json::from_value(serde_json::json!({
            "id": "1.21.1", "type": "release", "mainClass": "vanilla", "assets": "a",
            "assetIndex": {"id": "a", "sha1": "s", "url": "u"},
            "downloads": {"client": {"sha1": "s", "size": 1, "url": "u"}},
            "arguments": {"game": ["--a"], "jvm": ["-A"]},
            "libraries": [{"name": "org.ow2.asm:asm:9.6"}, {"name": "kept:lib:1"}],
        }))
        .unwrap();
        let profile: LoaderProfile = serde_json::from_value(serde_json::json!({
            "id": "fabric", "mainClass": "knot",
            "arguments": {"game": ["--b"], "jvm": ["-B"]},
            "libraries": [{"name": "org.ow2.asm:asm:9.7", "url": "https://m/"}],
        }))
        .unwrap();
        base.apply(profile);
        assert_eq!(base.main_class, "knot");
        let names: Vec<&str> = base.libraries.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["org.ow2.asm:asm:9.7", "kept:lib:1"]);
        assert_eq!(base.arguments.unwrap().game.len(), 2);
    }
}
