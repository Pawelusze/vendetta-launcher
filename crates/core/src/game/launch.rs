use std::collections::HashMap;
use std::env::{consts, join_paths};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::Stdio;

use tokio::process::{Child, Command};

use super::install::Installation;
use super::meta::{Argument, ArgumentValue, VersionMeta};
use super::rules::{self, Platform};
use crate::auth::GameSession;
use crate::error::{Error, Result};
use crate::paths::Paths;

const BRAND: &str = "vendetta";
const EBADARCH: i32 = 86;
const DEMO_ARGUMENT: &str = "--demo";
const GC_FLAGS: [&str; 6] = [
    "-XX:+UnlockExperimentalVMOptions",
    "-XX:+UseG1GC",
    "-XX:G1NewSizePercent=20",
    "-XX:G1ReservePercent=20",
    "-XX:MaxGCPauseMillis=50",
    "-XX:G1HeapRegionSize=32M",
];

pub struct Options {
    pub memory_mb: u32,
    pub jvm_args: Vec<String>,
    pub java: Option<PathBuf>,
    pub window: Option<(u32, u32)>,
    pub wrapper: Vec<String>,
}

pub fn split_arguments(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut quote = None;
    let mut started = false;
    for character in text.chars() {
        match (quote, character) {
            (Some(open), value) if value == open => quote = None,
            (Some(_), value) => current.push(value),
            (None, '"' | '\'') => {
                quote = Some(character);
                started = true;
            }
            (None, value) if value.is_whitespace() => {
                if started {
                    parts.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            (None, value) => {
                current.push(value);
                started = true;
            }
        }
    }
    if started {
        parts.push(current);
    }
    parts
}

pub fn spawn(
    paths: &Paths,
    installation: &Installation,
    session: &GameSession,
    options: &Options,
    game_dir: &Path,
) -> Result<Child> {
    let log_path = game_dir.join("logs/launcher.log");
    if let Some(parent) = log_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let log = File::create(log_path)?;

    let variables = variables(paths, installation, session, game_dir)?;
    let java = options.java.as_ref().unwrap_or(&installation.java);
    let mut command = match options.wrapper.split_first() {
        Some((program, rest)) => {
            let mut wrapped = Command::new(program);
            wrapped.args(rest).arg(java);
            wrapped
        }
        None => Command::new(java),
    };
    command
        .args(arguments(
            paths,
            &installation.meta,
            options,
            &variables,
            session.demo,
        ))
        .current_dir(game_dir)
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log);
    #[cfg(unix)]
    command.process_group(0);
    command.spawn().map_err(spawn_error)
}

fn spawn_error(error: std::io::Error) -> Error {
    if cfg!(target_os = "macos") && error.raw_os_error() == Some(EBADARCH) {
        Error::RosettaRequired
    } else {
        error.into()
    }
}

fn variables(
    paths: &Paths,
    installation: &Installation,
    session: &GameSession,
    game_dir: &Path,
) -> Result<HashMap<&'static str, String>> {
    let meta = &installation.meta;
    let display = |path: &Path| path.display().to_string();
    let classpath = join_paths(&installation.classpath)
        .map_err(std::io::Error::other)?
        .to_string_lossy()
        .into_owned();

    Ok(HashMap::from([
        ("auth_player_name", session.name.clone()),
        ("auth_uuid", session.uuid.clone()),
        ("auth_access_token", session.access_token.clone()),
        ("auth_session", session.access_token.clone()),
        ("auth_xuid", String::new()),
        ("clientid", String::new()),
        (
            "user_type",
            if session.offline { "legacy" } else { "msa" }.to_owned(),
        ),
        ("user_properties", "{}".to_owned()),
        ("version_name", installation.profile_id.clone()),
        ("version_type", meta.kind.clone()),
        ("assets_index_name", meta.assets.clone()),
        ("assets_root", display(&paths.assets())),
        (
            "game_assets",
            display(&paths.virtual_assets(&meta.asset_index.id)),
        ),
        ("game_directory", display(game_dir)),
        ("natives_directory", display(&paths.natives(&meta.id))),
        ("classpath", classpath),
        ("classpath_separator", classpath_separator().to_owned()),
        ("library_directory", display(&paths.libraries())),
        ("launcher_name", BRAND.to_owned()),
        ("launcher_version", env!("CARGO_PKG_VERSION").to_owned()),
    ]))
}

fn classpath_separator() -> &'static str {
    if consts::OS == "windows" { ";" } else { ":" }
}

fn arguments(
    paths: &Paths,
    meta: &VersionMeta,
    options: &Options,
    variables: &HashMap<&'static str, String>,
    demo: bool,
) -> Vec<String> {
    let platform = Platform::current();
    let mut result = vec![format!("-Xmx{}M", options.memory_mb)];
    result.extend(GC_FLAGS.map(str::to_owned));
    result.extend(options.jvm_args.iter().cloned());

    match &meta.arguments {
        Some(arguments) => result.extend(flatten(&arguments.jvm, platform, demo)),
        None => result.extend(
            [
                "-Djava.library.path=${natives_directory}",
                "-cp",
                "${classpath}",
            ]
            .map(str::to_owned),
        ),
    }
    if let Some(client) = meta
        .logging
        .as_ref()
        .and_then(|logging| logging.client.as_ref())
    {
        let path = paths.log_config(&client.file.id).display().to_string();
        result.push(client.argument.replace("${path}", &path));
    }
    result.push(meta.main_class.clone());

    match (&meta.arguments, &meta.minecraft_arguments) {
        (Some(arguments), _) => result.extend(flatten(&arguments.game, platform, demo)),
        (None, Some(legacy)) => {
            result.extend(legacy.split_whitespace().map(str::to_owned));
            if demo {
                result.push(DEMO_ARGUMENT.to_owned());
            }
        }
        (None, None) => {}
    }
    if let Some((width, height)) = options.window {
        result.extend([
            "--width".to_owned(),
            width.to_string(),
            "--height".to_owned(),
            height.to_string(),
        ]);
    }

    result
        .iter()
        .map(|argument| expand(argument, variables))
        .collect()
}

fn flatten(arguments: &[Argument], platform: Platform, demo: bool) -> Vec<String> {
    arguments
        .iter()
        .flat_map(|argument| match argument {
            Argument::Plain(value) => std::slice::from_ref(value),
            Argument::Conditional { rules, value } if rules::allowed_for(rules, platform, demo) => {
                match value {
                    ArgumentValue::One(single) => std::slice::from_ref(single),
                    ArgumentValue::Many(many) => many.as_slice(),
                }
            }
            Argument::Conditional { .. } => &[],
        })
        .cloned()
        .collect()
}

fn expand(template: &str, variables: &HashMap<&'static str, String>) -> String {
    let mut output = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("${") {
        let Some(length) = rest[start..].find('}') else {
            break;
        };
        output.push_str(&rest[..start]);
        let key = &rest[start + 2..start + length];
        match variables.get(key) {
            Some(value) => output.push_str(value),
            None => output.push_str(&rest[start..=start + length]),
        }
        rest = &rest[start + length + 1..];
    }
    output.push_str(rest);
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    fn variables() -> HashMap<&'static str, String> {
        HashMap::from([("name", "Alex".to_owned()), ("empty", String::new())])
    }

    #[test]
    fn splits_java_arguments_with_quotes() {
        assert_eq!(
            split_arguments(r#"-Xss2M  -Dname="a b" -Dx='c d' """#),
            ["-Xss2M", "-Dname=a b", "-Dx=c d", ""]
        );
        assert!(split_arguments("   ").is_empty());
    }

    #[test]
    fn expands_known_placeholders_only() {
        assert_eq!(expand("--user=${name}!", &variables()), "--user=Alex!");
        assert_eq!(expand("${empty}", &variables()), "");
        assert_eq!(expand("${quickPlayPath}", &variables()), "${quickPlayPath}");
        assert_eq!(expand("${name", &variables()), "${name");
    }

    #[test]
    fn drops_arguments_failing_rules() {
        let parsed: Vec<Argument> = serde_json::from_str(
            r#"["--plain",
                {"rules":[{"action":"allow","features":{"is_demo_user":true}}],"value":"--demo"},
                {"rules":[{"action":"allow","os":{"name":"osx"}}],"value":["-XstartOnFirstThread"]}]"#,
        )
        .unwrap();
        let platform = Platform {
            os: "osx",
            arch: "arm64",
        };
        assert_eq!(
            flatten(&parsed, platform, false),
            ["--plain", "-XstartOnFirstThread"]
        );
    }
}
