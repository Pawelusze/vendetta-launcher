use std::path::{Component, Path, PathBuf};

use crate::error::{Error, Result};

const APP_IDENTIFIER: &str = "dev.cobble.launcher";

#[derive(Clone, Debug)]
pub struct Paths {
    root: PathBuf,
}

impl Paths {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn default_root() -> Option<PathBuf> {
        #[cfg(target_os = "macos")]
        {
            std::env::var_os("HOME").map(|home| {
                PathBuf::from(home)
                    .join("Library")
                    .join("Application Support")
                    .join(APP_IDENTIFIER)
            })
        }
        #[cfg(windows)]
        {
            std::env::var_os("APPDATA").map(|dir| PathBuf::from(dir).join(APP_IDENTIFIER))
        }
        #[cfg(not(any(target_os = "macos", windows)))]
        {
            std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
                .map(|dir| dir.join(APP_IDENTIFIER))
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn image_cache(&self) -> PathBuf {
        self.root.join("cache/images")
    }

    pub fn settings(&self) -> PathBuf {
        self.root.join("settings.json")
    }

    pub fn accounts(&self) -> PathBuf {
        self.root.join("accounts.json")
    }

    pub fn version_manifest(&self) -> PathBuf {
        self.root.join("meta/version_manifest_v2.json")
    }

    pub fn runtime_index(&self) -> PathBuf {
        self.root.join("meta/java_runtimes.json")
    }

    pub fn versions(&self) -> PathBuf {
        self.root.join("versions")
    }

    pub fn runtime_dir(&self, component: &str, platform: &str) -> PathBuf {
        self.root.join("runtime").join(component).join(platform)
    }

    pub fn runtime_manifest(&self, component: &str, platform: &str) -> PathBuf {
        self.root
            .join("meta/runtime")
            .join(format!("{component}-{platform}.json"))
    }

    pub fn version_dir(&self, id: &str) -> PathBuf {
        self.versions().join(id)
    }

    pub fn version_json(&self, id: &str) -> PathBuf {
        self.version_dir(id).join(format!("{id}.json"))
    }

    pub fn client_jar(&self, id: &str) -> PathBuf {
        self.version_dir(id).join(format!("{id}.jar"))
    }

    pub fn natives(&self, id: &str) -> PathBuf {
        self.version_dir(id).join("natives")
    }

    pub fn libraries(&self) -> PathBuf {
        self.root.join("libraries")
    }

    pub fn library(&self, relative: &str) -> PathBuf {
        self.libraries().join(relative)
    }

    pub fn assets(&self) -> PathBuf {
        self.root.join("assets")
    }

    pub fn asset_index(&self, id: &str) -> PathBuf {
        self.assets().join("indexes").join(format!("{id}.json"))
    }

    pub fn asset_object(&self, hash: &str) -> PathBuf {
        let bucket = hash.get(..2).unwrap_or(hash);
        self.assets().join("objects").join(bucket).join(hash)
    }

    pub fn virtual_assets(&self, id: &str) -> PathBuf {
        self.assets().join("virtual").join(id)
    }

    pub fn log_config(&self, id: &str) -> PathBuf {
        self.assets().join("log_configs").join(id)
    }

    pub fn instances(&self) -> PathBuf {
        self.root.join("instances")
    }

    pub fn instance_dir(&self, id: &str) -> PathBuf {
        self.instances().join(id)
    }

    pub fn instance_file(&self, id: &str) -> PathBuf {
        self.instance_dir(id).join("instance.json")
    }

    pub fn game(&self, id: &str) -> PathBuf {
        self.instance_dir(id).join("game")
    }

    pub fn game_log(&self, id: &str) -> PathBuf {
        self.game(id).join("logs/launcher.log")
    }

    pub fn skin_cache(&self, key: &str) -> PathBuf {
        self.root.join("cache/skins").join(format!("{key}.png"))
    }

    pub fn texture_cache_root(&self) -> PathBuf {
        self.root.join("cache/textures")
    }

    pub fn texture_cache(&self, version: &str, name: &str) -> PathBuf {
        self.texture_cache_root()
            .join(version)
            .join(format!("{name}.png"))
    }

    pub fn font_layout_cache(&self, version: &str) -> PathBuf {
        self.texture_cache_root()
            .join(version)
            .join("font_default.json")
    }
}

pub fn safe_relative(path: &str) -> Result<PathBuf> {
    let candidate = Path::new(path);
    let safe = !path.is_empty()
        && !path.contains('\\')
        && candidate
            .components()
            .all(|component| matches!(component, Component::Normal(_)));
    if safe {
        Ok(candidate.to_owned())
    } else {
        Err(Error::UnsafePack(path.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_escaping_paths() {
        assert!(safe_relative("mods/a.jar").is_ok());
        for path in ["../a", "mods/../../a", "/etc/passwd", "", "mods\\..\\a"] {
            assert!(safe_relative(path).is_err(), "{path}");
        }
    }
}
