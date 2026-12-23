use crate::error::{Error, Result};
use crate::instances::ContentKind;
use crate::modrinth;

pub const MICROSOFT_SETUP_URL: &str = "https://aka.ms/mce-reviewappid";

pub fn modrinth_project_url(project_id: &str) -> Result<String> {
    let id = modrinth::checked_id(project_id)?;
    Ok(format!("https://modrinth.com/project/{id}"))
}

pub fn curseforge_search_url(kind: &str) -> Result<String> {
    let class = match ContentKind::from_project_type(kind) {
        Some(ContentKind::Mod) => "mc-mods",
        Some(ContentKind::Resourcepack) => "texture-packs",
        Some(ContentKind::Shader) => "shaders",
        None => return Err(Error::InvalidInput(kind.to_owned())),
    };
    Ok(format!(
        "https://www.curseforge.com/minecraft/search?class={class}"
    ))
}
