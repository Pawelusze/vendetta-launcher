use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Paths {
    root: PathBuf,
}

impl Paths {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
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
        self.assets().join("objects").join(&hash[..2]).join(hash)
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

    pub fn screenshot_thumb(&self, id: &str, key: &str) -> PathBuf {
        self.root
            .join("cache/thumbs")
            .join(id)
            .join(format!("{key}.jpg"))
    }
}
