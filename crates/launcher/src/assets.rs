use gpui::{App, AssetSource, Result, SharedString};
use rust_embed::RustEmbed;
use std::borrow::Cow;

#[derive(RustEmbed)]
#[folder = "assets"]
#[include = "backgrounds/*.webp"]
#[include = "fonts/*.ttf"]
#[include = "icons/*.svg"]
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path.is_empty() {
            return Ok(None);
        }
        Ok(Self::get(path).map(|file| file.data))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(Self::iter()
            .filter(|entry| entry.starts_with(path))
            .map(SharedString::from)
            .collect())
    }
}

pub fn load_embedded_fonts(cx: &App) {
    let fonts: Vec<Cow<'static, [u8]>> = [
        "fonts/Geist.ttf",
        "fonts/Unbounded.ttf",
        "fonts/JetBrainsMono.ttf",
    ]
    .into_iter()
    .filter_map(|path| Assets::get(path).map(|file| file.data))
    .collect();
    if !fonts.is_empty() {
        let _ = cx.text_system().add_fonts(fonts);
    }
}
