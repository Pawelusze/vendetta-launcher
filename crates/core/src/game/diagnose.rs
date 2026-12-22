use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const TAIL_BYTES: u64 = 256 * 1024;
const PLATFORM_IDS: [&str; 4] = ["minecraft", "fabricloader", "java", "quilt_loader"];
const MARKERS: [&str; 3] = ["Remove mod '", "Replace mod '", "Mod '"];
const MAX_TAIL_LINES: usize = 12;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CrashCause {
    IncompatibleMods(Vec<String>),
    OutOfMemory,
    WrongJava { required: Option<u32> },
    GraphicsDriver,
    Generic,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CrashDiagnosis {
    pub cause: CrashCause,
    pub exit_code: i32,
    pub summary: String,
    pub tail: Vec<String>,
}

pub fn incompatible_mods(log: &Path) -> Vec<String> {
    let Some(text) = read_tail(log) else {
        return Vec::new();
    };
    parse_incompatible(&text)
}

pub fn diagnose_crash(log: &Path, exit_code: i32) -> CrashDiagnosis {
    let text = read_tail(log).unwrap_or_default();
    analyze_text(&text, exit_code)
}

fn read_tail(log: &Path) -> Option<String> {
    let mut file = std::fs::File::open(log).ok()?;
    let length = file.metadata().map_or(0, |metadata| metadata.len());
    file.seek(SeekFrom::Start(length.saturating_sub(TAIL_BYTES)))
        .ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn analyze_text(log: &str, exit_code: i32) -> CrashDiagnosis {
    let tail = extract_error_tail(log);
    let summary = tail
        .last()
        .cloned()
        .unwrap_or_else(|| format!("Exit code {exit_code}"));

    let mods = parse_incompatible(log);
    if !mods.is_empty() {
        return CrashDiagnosis {
            cause: CrashCause::IncompatibleMods(mods),
            exit_code,
            summary,
            tail,
        };
    }

    if is_out_of_memory(log) {
        return CrashDiagnosis {
            cause: CrashCause::OutOfMemory,
            exit_code,
            summary,
            tail,
        };
    }

    if let Some(required) = parse_wrong_java(log) {
        return CrashDiagnosis {
            cause: CrashCause::WrongJava { required },
            exit_code,
            summary,
            tail,
        };
    }

    if is_graphics_crash(log) {
        return CrashDiagnosis {
            cause: CrashCause::GraphicsDriver,
            exit_code,
            summary,
            tail,
        };
    }

    CrashDiagnosis {
        cause: CrashCause::Generic,
        exit_code,
        summary,
        tail,
    }
}

fn is_out_of_memory(log: &str) -> bool {
    log.contains("java.lang.OutOfMemoryError")
        || log.contains("Java heap space")
        || log.contains("GC overhead limit exceeded")
        || log.contains("OutOfMemoryError: Metaspace")
}

fn parse_wrong_java(log: &str) -> Option<Option<u32>> {
    if !log.contains("UnsupportedClassVersionError") {
        return None;
    }
    for line in log.lines() {
        if let Some(idx) = line.find("class file version ") {
            let rest = &line[idx + "class file version ".len()..];
            let major_str: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(major) = major_str.parse::<u32>()
                && major >= 45
            {
                return Some(Some(major - 44));
            }
        }
    }
    Some(None)
}

fn is_graphics_crash(log: &str) -> bool {
    log.contains("GLFW error")
        || log.contains("Pixel format not accelerated")
        || log.contains("GLException")
        || log.contains("OpenGL context")
}

fn extract_error_tail(log: &str) -> Vec<String> {
    let lines: Vec<&str> = log
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let important: Vec<String> = lines
        .iter()
        .copied()
        .filter(|l| {
            l.contains("/ERROR]")
                || l.contains("/FATAL]")
                || l.contains("Exception")
                || l.contains("Error:")
                || l.starts_with("Caused by:")
                || l.contains("OutOfMemoryError")
                || l.contains("GLFW error")
        })
        .map(str::to_owned)
        .collect();
    if !important.is_empty() {
        let start = important.len().saturating_sub(MAX_TAIL_LINES);
        return important[start..].to_vec();
    }
    let start = lines.len().saturating_sub(MAX_TAIL_LINES);
    lines[start..].iter().map(|s| (*s).to_owned()).collect()
}

fn parse_incompatible(log: &str) -> Vec<String> {
    let mut names = parse_fabric_incompatible(log);
    if names.is_empty() {
        names = parse_forge_incompatible(log);
    }
    names
}

fn parse_fabric_incompatible(log: &str) -> Vec<String> {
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

fn parse_forge_incompatible(log: &str) -> Vec<String> {
    if !log.contains("ModLoadingException")
        && !log.contains("Missing or unsupported mandatory dependencies")
        && !log.contains("Incompatible mod set")
    {
        return Vec::new();
    }
    let mut names: Vec<String> = Vec::new();
    for line in log.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("Mod ")
            && let Some(end) = rest.find(" requires ")
        {
            let name = rest[..end].trim_matches(|c| c == '\'' || c == '"' || c == ' ');
            if !name.is_empty()
                && !PLATFORM_IDS.contains(&name.to_ascii_lowercase().as_str())
                && !names.iter().any(|known| known == name)
            {
                names.push(name.to_owned());
            }
        } else if let Some(idx) = trimmed.find("Mod ID: '") {
            let rest = &trimmed[idx + "Mod ID: '".len()..];
            if let Some(end) = rest.find('\'') {
                let id = &rest[..end];
                if !id.is_empty()
                    && !PLATFORM_IDS.contains(&id)
                    && id != "forge"
                    && id != "neoforge"
                    && !names.iter().any(|known| known == id)
                {
                    names.push(id.to_owned());
                }
            }
        }
    }
    names
}

#[cfg(test)]
mod tests {
    use super::{CrashCause, analyze_text, parse_incompatible};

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
        assert_eq!(
            parse_incompatible(log),
            vec!["Sodium", "Fabric API", "Iris"]
        );
    }

    #[test]
    fn ignores_ordinary_crashes() {
        assert!(
            parse_incompatible(
                "Exception in thread main java.lang.NullPointerException\n - Mod 'X' (x) is fine"
            )
            .is_empty()
        );
    }

    #[test]
    fn detects_forge_missing_dependency() {
        let log = "net.minecraftforge.fml.ModLoadingException: Missing or unsupported mandatory dependencies:\n\
            \tMod ID: 'create', Requested by: 'createaddition', Expected range: '[0.5.1,)'\n";
        let diag = analyze_text(log, 1);
        assert_eq!(
            diag.cause,
            CrashCause::IncompatibleMods(vec!["create".into()])
        );
    }

    #[test]
    fn detects_out_of_memory() {
        let log = "[Render thread/ERROR]: java.lang.OutOfMemoryError: Java heap space\n";
        let diag = analyze_text(log, 1);
        assert_eq!(diag.cause, CrashCause::OutOfMemory);
        assert!(!diag.tail.is_empty());
    }

    #[test]
    fn detects_wrong_java_version() {
        let log = "java.lang.UnsupportedClassVersionError: net/minecraft/client/main/Main has been compiled by a more recent version of the Java Runtime (class file version 65.0), this version only recognizes class file versions up to 61.0";
        let diag = analyze_text(log, 1);
        assert_eq!(diag.cause, CrashCause::WrongJava { required: Some(21) });
    }

    #[test]
    fn detects_graphics_crash() {
        let log = "[Render thread/ERROR]: GLFW error 65542: WGL: The driver does not appear to support OpenGL";
        let diag = analyze_text(log, 255);
        assert_eq!(diag.cause, CrashCause::GraphicsDriver);
    }
}
