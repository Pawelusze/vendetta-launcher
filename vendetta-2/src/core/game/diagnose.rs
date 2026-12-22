use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const TAIL_BYTES: u64 = 256 * 1024;
const PLATFORM_IDS: [&str; 4] = ["minecraft", "fabricloader", "java", "quilt_loader"];
const MARKERS: [&str; 3] = ["Remove mod '", "Replace mod '", "Mod '"];

pub fn incompatible_mods(log: &Path) -> Vec<String> {
    let Ok(mut file) = std::fs::File::open(log) else {
        return Vec::new();
    };
    let length = file.metadata().map_or(0, |metadata| metadata.len());
    if file
        .seek(SeekFrom::Start(length.saturating_sub(TAIL_BYTES)))
        .is_err()
    {
        return Vec::new();
    }
    let mut bytes = Vec::new();
    if file.read_to_end(&mut bytes).is_err() {
        return Vec::new();
    }
    parse(&String::from_utf8_lossy(&bytes))
}

fn parse(log: &str) -> Vec<String> {
    if !log.contains("mods are incompatible") {
        return Vec::new();
    }
    let mut names: Vec<String> = Vec::new();
    for line in log.lines() {
        let trimmed = line
            .trim_start_matches(|character: char| character.is_whitespace() || character == '-')
            .trim();
        let Some(rest) = MARKERS
            .iter()
            .find_map(|marker| trimmed.strip_prefix(marker))
        else {
            continue;
        };
        if trimmed.starts_with("Mod '")
            && !trimmed.contains(" requires ")
            && !trimmed.contains(" is incompatible")
        {
            continue;
        }
        let Some(end) = rest.find("' (") else {
            continue;
        };
        let name = &rest[..end];
        let id = rest[end + 3..].split(')').next().unwrap_or_default();
        if PLATFORM_IDS.contains(&id) || names.iter().any(|known| known == name) {
            continue;
        }
        names.push(name.to_owned());
    }
    names
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn finds_offending_mods_in_fabric_report() {
        let log = "[main/ERROR]: Incompatible mods found!\n\
			net.fabricmc.loader.impl.FormattedException: Some of your mods are incompatible with the game or each other!\n\
			A potential solution has been determined, this may resolve your problem:\n\
			\t - Remove mod 'Sodium' (sodium) 0.5.8+mc1.20.4.\n\
			\t - Replace mod 'Fabric API' (fabric-api) 0.92.0 with any version that is compatible with...\n\
			More details:\n\
			\t - Mod 'Sodium' (sodium) 0.5.8 requires version 1.20.4 of 'Minecraft' (minecraft), but only the wrong version is present: 1.21!\n\
			\t - Mod 'Iris' (iris) 1.7 requires any version of 'Sodium' (sodium), which is missing!\n";
        assert_eq!(parse(log), vec!["Sodium", "Fabric API", "Iris"]);
    }

    #[test]
    fn ignores_ordinary_crashes() {
        assert!(
            parse(
                "Exception in thread main java.lang.NullPointerException\n - Mod 'X' (x) is fine"
            )
            .is_empty()
        );
    }
}
