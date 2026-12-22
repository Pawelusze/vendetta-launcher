use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, RwLock, RwLockReadGuard};

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::error::Result;

pub fn load<T: DeserializeOwned + Default>(path: &Path) -> Result<T> {
    match fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes).unwrap_or_else(|_| {
            let _ = fs::rename(path, path.with_extension("corrupt"));
            T::default()
        })),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(T::default()),
        Err(error) => Err(error.into()),
    }
}

pub fn save<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, serde_json::to_vec_pretty(value)?)?;
    fs::rename(temporary, path)?;
    Ok(())
}

pub struct Persisted<T> {
    path: PathBuf,
    value: RwLock<T>,
    // Serializes disk writes without blocking concurrent in-memory readers.
    write: Mutex<()>,
}

impl<T> Persisted<T>
where
    T: Clone + PartialEq + Serialize + DeserializeOwned + Default,
{
    pub fn load(path: PathBuf) -> Result<Self> {
        let value = load(&path)?;
        Ok(Self {
            path,
            value: RwLock::new(value),
            write: Mutex::new(()),
        })
    }

    pub fn get(&self) -> T {
        self.read_guard().clone()
    }

    pub fn read<R>(&self, inspect: impl FnOnce(&T) -> R) -> R {
        inspect(&self.read_guard())
    }

    pub fn update(&self, change: impl FnOnce(&mut T)) -> Result<T> {
        self.try_update(|value| {
            change(value);
            Ok(())
        })
    }

    pub fn try_update(&self, change: impl FnOnce(&mut T) -> Result<()>) -> Result<T> {
        let _writing = self.write.lock().expect("persisted write lock");
        let current = self.read_guard().clone();
        let mut next = current.clone();
        change(&mut next)?;
        if next != current {
            save(&self.path, &next)?;
            self.value
                .write()
                .expect("persisted value lock")
                .clone_from(&next);
        }
        Ok(next)
    }

    fn read_guard(&self) -> RwLockReadGuard<'_, T> {
        self.value.read().expect("persisted value lock")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let directory = std::env::temp_dir().join(format!("cobble-{name}-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        directory
    }

    #[test]
    fn corrupt_files_are_set_aside_instead_of_blocking_startup() {
        let directory = scratch("store");
        let path = directory.join("settings.json");
        fs::write(&path, "{broken").unwrap();
        let value: Vec<String> = load(&path).unwrap();
        assert!(value.is_empty());
        assert!(directory.join("settings.corrupt").is_file());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn failed_update_leaves_memory_and_disk_untouched() {
        let directory = scratch("persisted");
        let path = directory.join("list.json");
        let store: Persisted<Vec<u32>> = Persisted::load(path.clone()).unwrap();
        store.update(|list| list.push(1)).unwrap();
        let failed = store.try_update(|list| {
            list.push(2);
            Err(crate::error::Error::Busy)
        });
        assert!(failed.is_err());
        assert_eq!(store.get(), [1]);
        assert_eq!(load::<Vec<u32>>(&path).unwrap(), [1]);
        fs::remove_dir_all(directory).unwrap();
    }
}
