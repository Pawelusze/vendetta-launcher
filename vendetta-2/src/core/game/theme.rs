use std::fs;
use std::io::{ErrorKind, Result};
use std::path::Path;

const FOLDER: &str = "Vendetta";
const ENTRY: &str = "file/Vendetta";
const LEGACY_FOLDERS: &[&str] = &["Cobble"];
const OPTION: &str = "resourcePacks:";

macro_rules! files {
    ($($path:literal),* $(,)?) => {
        &[$(($path, include_bytes!(concat!("../../../assets/theme/", $path)).as_slice())),*]
    };
}

const FILES: &[(&str, &[u8])] = files![
    "pack.mcmeta",
    "assets/minecraft/textures/gui/title/background/panorama_overlay.png",
    "assets/minecraft/textures/gui/sprites/widget/button.png",
    "assets/minecraft/textures/gui/sprites/widget/button.png.mcmeta",
    "assets/minecraft/textures/gui/sprites/widget/button_highlighted.png",
    "assets/minecraft/textures/gui/sprites/widget/button_highlighted.png.mcmeta",
    "assets/minecraft/textures/gui/sprites/widget/button_disabled.png",
    "assets/minecraft/textures/gui/sprites/widget/button_disabled.png.mcmeta",
    "assets/minecraft/textures/gui/sprites/widget/slider.png",
    "assets/minecraft/textures/gui/sprites/widget/slider.png.mcmeta",
    "assets/minecraft/textures/gui/sprites/widget/slider_highlighted.png",
    "assets/minecraft/textures/gui/sprites/widget/slider_highlighted.png.mcmeta",
    "assets/minecraft/textures/gui/sprites/widget/slider_handle.png",
    "assets/minecraft/textures/gui/sprites/widget/slider_handle.png.mcmeta",
    "assets/minecraft/textures/gui/sprites/widget/slider_handle_highlighted.png",
    "assets/minecraft/textures/gui/sprites/widget/slider_handle_highlighted.png.mcmeta",
];

pub fn apply(game_dir: &Path, enabled: bool) -> Result<()> {
    for folder in LEGACY_FOLDERS {
        let legacy = game_dir.join("resourcepacks").join(folder);
        if legacy.join("pack.mcmeta").is_file() {
            fs::remove_dir_all(legacy)?;
        }
    }
    let pack = game_dir.join("resourcepacks").join(FOLDER);
    if enabled {
        for (relative, bytes) in FILES {
            let target = pack.join(relative);
            if fs::read(&target).is_ok_and(|current| current == *bytes) {
                continue;
            }
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(target, bytes)?;
        }
    } else if pack.join("pack.mcmeta").is_file() {
        fs::remove_dir_all(pack)?;
    }

    let options = game_dir.join("options.txt");
    let current = match fs::read_to_string(&options) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error),
    };
    let next = with_pack(&current, enabled);
    if next != current {
        fs::write(options, next)?;
    }
    Ok(())
}

fn with_pack(options: &str, enabled: bool) -> String {
    let mut listed = false;
    let mut lines: Vec<String> = options
        .lines()
        .map(|line| {
            let Some(list) = line.strip_prefix(OPTION) else {
                return line.to_owned();
            };
            listed = true;
            let Ok(mut packs) = serde_json::from_str::<Vec<String>>(list) else {
                return line.to_owned();
            };
            packs.retain(|pack| {
                pack != ENTRY
                    && !LEGACY_FOLDERS
                        .iter()
                        .any(|folder| pack.strip_prefix("file/") == Some(folder))
            });
            if enabled {
                packs.push(ENTRY.to_owned());
            }
            format!("{OPTION}{}", serde_json::Value::from(packs))
        })
        .collect();
    if !listed && enabled {
        lines.push(format!(r#"{OPTION}["vanilla","{ENTRY}"]"#));
    }
    if lines.is_empty() {
        return String::new();
    }
    lines.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::with_pack;

    #[test]
    fn pack_is_listed_once_and_last() {
        let fresh = with_pack("", true);
        assert_eq!(fresh, "resourcePacks:[\"vanilla\",\"file/Vendetta\"]\n");
        assert_eq!(with_pack(&fresh, true), fresh);

        let existing = "fov:0.5\nresourcePacks:[\"vanilla\",\"fabric\",\"file/Other.zip\"]\n";
        assert_eq!(
            with_pack(existing, true),
            "fov:0.5\nresourcePacks:[\"vanilla\",\"fabric\",\"file/Other.zip\",\"file/Vendetta\"]\n"
        );

        let renamed = "resourcePacks:[\"vanilla\",\"file/Cobble\"]\n";
        assert_eq!(
            with_pack(renamed, true),
            "resourcePacks:[\"vanilla\",\"file/Vendetta\"]\n"
        );
    }

    #[test]
    fn pack_is_removed_when_disabled() {
        let themed = "resourcePacks:[\"vanilla\",\"file/Cobble\"]\nfov:0.5\n";
        assert_eq!(
            with_pack(themed, false),
            "resourcePacks:[\"vanilla\"]\nfov:0.5\n"
        );
        assert_eq!(with_pack("", false), "");
        assert_eq!(with_pack("fov:0.5\n", false), "fov:0.5\n");
    }
}
