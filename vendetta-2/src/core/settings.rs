use std::path::Path;
use std::sync::{LazyLock, Mutex};

use serde::{Deserialize, Serialize};
use sysinfo::System;

use crate::core::error::{Error, Result};
use crate::core::paths::Paths;
use crate::core::store;

pub const MEMORY_RANGE_MB: (u32, u32) = (1024, 32768);
const WINDOW_RANGE: (u32, u32) = (240, 7680);
const DEFAULT_MEMORY_MB: u32 = 4096;
const SYSTEM_RESERVE_MB: u64 = 2048;
const MEMORY_STEP_MB: u64 = 256;
const DEFAULT_LANGUAGE: &str = "pl";

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub instance: Option<String>,
    pub memory_auto: bool,
    pub memory_mb: u32,
    pub jvm_args: String,
    pub java_path: String,
    pub ms_client_id: String,
    pub language: String,
    pub open_console: bool,
    pub minimize_on_launch: bool,
    pub game_width: u32,
    pub game_height: u32,
    pub game_theme: bool,
    pub setup_done: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            instance: None,
            memory_auto: true,
            memory_mb: DEFAULT_MEMORY_MB,
            jvm_args: String::new(),
            java_path: String::new(),
            ms_client_id: String::new(),
            language: DEFAULT_LANGUAGE.to_owned(),
            open_console: true,
            minimize_on_launch: false,
            game_width: 0,
            game_height: 0,
            game_theme: true,
            setup_done: false,
        }
    }
}

impl Settings {
    pub fn memory_for(&self, modpack: bool) -> u32 {
        if !self.memory_auto {
            return self.memory_mb;
        }
        let advice = memory_advice();
        if modpack {
            advice.modpack
        } else {
            advice.standard
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct MemoryAdvice {
    pub standard: u32,
    pub modpack: u32,
}

fn advice_for(total_mb: u64) -> MemoryAdvice {
    let free_for_system = total_mb.saturating_sub(SYSTEM_RESERVE_MB);
    let share = |part: u64, low: u64, high: u64| {
        let wanted = (total_mb * part / 8)
            .clamp(low, high)
            .min(free_for_system.max(low));
        (wanted - wanted % MEMORY_STEP_MB) as u32
    };
    MemoryAdvice {
        standard: share(2, 2048, 8192),
        modpack: share(3, 3072, 12288).min(free_for_system.max(2048) as u32),
    }
}

pub fn memory_advice() -> MemoryAdvice {
    static ADVICE: LazyLock<MemoryAdvice> = LazyLock::new(|| {
        let mut system = System::new();
        system.refresh_memory();
        advice_for(system.total_memory() / (1024 * 1024))
    });
    *ADVICE
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalSettings {
    pub memory_auto: bool,
    pub memory_mb: u32,
    pub jvm_args: String,
    pub java_path: String,
    pub ms_client_id: String,
    pub language: String,
    pub open_console: bool,
    pub minimize_on_launch: bool,
    pub game_width: u32,
    pub game_height: u32,
    pub game_theme: bool,
}

fn window_size(width: u32, height: u32) -> (u32, u32) {
    if width == 0 || height == 0 {
        return (0, 0);
    }
    (
        width.clamp(WINDOW_RANGE.0, WINDOW_RANGE.1),
        height.clamp(WINDOW_RANGE.0, WINDOW_RANGE.1),
    )
}

pub struct SettingsStore {
    paths: Paths,
    current: Mutex<Settings>,
}

impl SettingsStore {
    pub fn load(paths: Paths) -> Result<Self> {
        let current = store::read_or_default(&paths.settings())?;
        Ok(Self {
            paths,
            current: Mutex::new(current),
        })
    }

    pub fn get(&self) -> Settings {
        self.current
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }

    pub fn select_instance(&self, id: String) -> Result<()> {
        self.update(|settings| settings.instance = Some(id))?;
        Ok(())
    }

    pub fn save_global(&self, next: GlobalSettings) -> Result<Settings> {
        let java_path = next.java_path.trim().to_owned();
        if !java_path.is_empty() && !Path::new(&java_path).is_file() {
            return Err(Error::InvalidJavaPath(java_path));
        }
        let (minimum, maximum) = MEMORY_RANGE_MB;
        self.update(|settings| {
            settings.memory_auto = next.memory_auto;
            settings.memory_mb = next.memory_mb.clamp(minimum, maximum);
            settings.jvm_args = next.jvm_args.trim().to_owned();
            settings.java_path = java_path;
            settings.ms_client_id = next.ms_client_id.trim().to_owned();
            settings.language = if next.language == "en" {
                "en"
            } else {
                DEFAULT_LANGUAGE
            }
            .to_owned();
            settings.open_console = next.open_console;
            settings.minimize_on_launch = next.minimize_on_launch;
            settings.game_theme = next.game_theme;
            (settings.game_width, settings.game_height) =
                window_size(next.game_width, next.game_height);
        })
    }

    pub fn complete_setup(&self) -> Result<Settings> {
        self.update(|settings| settings.setup_done = true)
    }

    fn update(&self, change: impl FnOnce(&mut Settings)) -> Result<Settings> {
        let (snapshot, changed) = {
            let mut current = self
                .current
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            let before = current.clone();
            change(&mut current);
            let changed = *current != before;
            (current.clone(), changed)
        };
        if changed {
            store::write(&self.paths.settings(), &snapshot)?;
        }
        Ok(snapshot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_follows_installed_ram() {
        let advice = |standard, modpack| MemoryAdvice { standard, modpack };
        assert_eq!(advice_for(4096), advice(2048, 2048));
        assert_eq!(advice_for(8192), advice(2048, 3072));
        assert_eq!(advice_for(16384), advice(4096, 6144));
        assert_eq!(advice_for(32768), advice(8192, 12288));
        assert_eq!(advice_for(131072), advice(8192, 12288));
    }

    #[test]
    fn window_size_needs_both_sides() {
        assert_eq!(window_size(1280, 0), (0, 0));
        assert_eq!(window_size(1280, 720), (1280, 720));
        assert_eq!(window_size(10, 99_999), (240, 7680));
    }
}
