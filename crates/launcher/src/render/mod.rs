pub mod art;
pub mod blocks;
pub mod image_queue;
mod panel_anim;
pub mod pixelfont;
pub mod scene_model;
pub mod textures;
pub mod tint;

#[cfg(all(target_os = "macos", not(feature = "portable-render")))]
mod metal;
#[cfg(any(not(target_os = "macos"), feature = "portable-render"))]
mod portable;

#[cfg(all(target_os = "macos", not(feature = "portable-render")))]
pub use self::metal::surface;
#[cfg(any(not(target_os = "macos"), feature = "portable-render"))]
pub use self::portable::surface;
