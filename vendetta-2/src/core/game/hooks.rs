use std::path::Path;
use std::process::Stdio;

use tokio::process::Command;

use crate::core::error::Result;

pub struct Context<'a> {
    pub name: &'a str,
    pub id: &'a str,
    pub instance_dir: &'a Path,
    pub game_dir: &'a Path,
    pub java: &'a Path,
}

pub async fn run(command: &str, context: &Context<'_>) -> Result<bool> {
    let mut shell = shell(command);
    shell
        .current_dir(context.game_dir)
        .env("INST_NAME", context.name)
        .env("INST_ID", context.id)
        .env("INST_DIR", context.instance_dir)
        .env("INST_MC_DIR", context.game_dir)
        .env("INST_JAVA", context.java)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    Ok(shell.status().await?.success())
}

#[cfg(windows)]
fn shell(command: &str) -> Command {
    let mut shell = Command::new("cmd");
    shell.arg("/C").arg(command);
    shell
}

#[cfg(not(windows))]
fn shell(command: &str) -> Command {
    let mut shell = Command::new("sh");
    shell.arg("-c").arg(command);
    shell
}
