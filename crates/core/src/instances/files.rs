use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::clock::now_ms;
use crate::error::Result;

static NEXT_UNDO: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UndoTicket {
    pub staged: PathBuf,
    pub original: PathBuf,
}

pub fn has_extension(name: &str, extension: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|found| found.eq_ignore_ascii_case(extension))
}

pub fn trash(path: &Path) -> Result<()> {
    let mut context = trash::TrashContext::default();
    #[cfg(target_os = "macos")]
    {
        use trash::macos::{DeleteMethod, TrashContextExtMacos};
        context.set_delete_method(DeleteMethod::NsFileManager);
    }
    context.delete(path)?;
    Ok(())
}

/// Move `original` into `<root>/.undo/<token>/<name>` so it can be restored in O(1)
/// before being flushed to the OS Trash.
pub fn stage_trash(root: &Path, original: &Path) -> Result<UndoTicket> {
    let seq = NEXT_UNDO.fetch_add(1, Ordering::Relaxed);
    let slot = root.join(".undo").join(format!("{}-{seq}", now_ms()));
    fs::create_dir_all(&slot)?;
    let name = original
        .file_name()
        .map(std::ffi::OsStr::to_os_string)
        .unwrap_or_else(|| "item".into());
    let staged = slot.join(name);
    if let Err(err) = fs::rename(original, &staged) {
        let _ = fs::remove_dir_all(&slot);
        return Err(err.into());
    }
    Ok(UndoTicket {
        staged,
        original: original.to_path_buf(),
    })
}

pub fn restore_trash(ticket: &UndoTicket) -> Result<()> {
    if let Some(parent) = ticket.original.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::rename(&ticket.staged, &ticket.original)?;
    if let Some(slot) = ticket.staged.parent() {
        let _ = fs::remove_dir(slot);
    }
    Ok(())
}

pub fn commit_trash(ticket: &UndoTicket) {
    if ticket.staged.exists() {
        let _ = trash(&ticket.staged);
    }
    if let Some(slot) = ticket.staged.parent() {
        let _ = fs::remove_dir_all(slot);
    }
}

/// Flush any leftover staged `.undo` items from a previous run into the OS Trash.
pub fn flush_stale_trash(root: &Path) {
    let undo_dir = root.join(".undo");
    let Ok(slots) = fs::read_dir(&undo_dir) else {
        return;
    };
    for slot in slots.flatten() {
        let slot_path = slot.path();
        if let Ok(items) = fs::read_dir(&slot_path) {
            for item in items.flatten() {
                let _ = trash(&item.path());
            }
        }
        let _ = fs::remove_dir_all(&slot_path);
    }
    let _ = fs::remove_dir(&undo_dir);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stage_and_restore_roundtrips_file() {
        let base = std::env::temp_dir().join(format!("cobble-undo-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let original = base.join("mods/sodium.jar");
        fs::create_dir_all(original.parent().unwrap()).unwrap();
        fs::write(&original, b"hello").unwrap();

        let ticket = stage_trash(&base, &original).unwrap();
        assert!(!original.exists());
        assert!(ticket.staged.exists());

        restore_trash(&ticket).unwrap();
        assert!(original.exists());
        assert_eq!(fs::read(&original).unwrap(), b"hello");

        let _ = fs::remove_dir_all(&base);
    }
}
