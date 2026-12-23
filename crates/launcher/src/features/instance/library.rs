use std::collections::HashSet;
use std::path::Path;

use cobble_core::instances::files;
use cobble_core::instances::library::LibraryFolder;
use cobble_core::paths::Paths;
use gpui::Context;

use crate::render::textures::{cached_local_image, load_local_image};
use crate::state::notices::UndoPayload;
use crate::state::store::AppStore;
use crate::state::task::spawn_core_blocking;

pub struct LibraryList<T> {
    pub instance_id: String,
    pub items: Option<Vec<T>>,
    pub armed: Option<String>,
    pending_images: HashSet<String>,
    was_busy: bool,
    ticket: u64,
}

impl<T> LibraryList<T> {
    pub fn new(instance_id: String) -> Self {
        Self {
            instance_id,
            items: None,
            armed: None,
            pending_images: HashSet::new(),
            was_busy: false,
            ticket: 0,
        }
    }

    pub fn is_armed(&self, name: &str) -> bool {
        self.armed.as_deref() == Some(name)
    }
}

pub trait LibraryTab: Sized + 'static {
    type Item: Send + 'static;
    const FOLDER: LibraryFolder;

    fn load(paths: &Paths, instance_id: &str) -> Vec<Self::Item>;
    fn list(&mut self) -> &mut LibraryList<Self::Item>;

    fn start(&mut self, cx: &mut Context<Self>) {
        let instances = AppStore::of(cx).instances;
        let list = self.list();
        list.was_busy = instances.read(cx).is_busy(&list.instance_id);
        cx.observe(&instances, |this, instances, cx| {
            let list = this.list();
            let busy = instances.read(cx).is_busy(&list.instance_id);
            let finished = list.was_busy && !busy;
            list.was_busy = busy;
            if finished {
                this.reload(cx);
            }
        })
        .detach();
        self.reload(cx);
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        let list = self.list();
        list.ticket += 1;
        let ticket = list.ticket;
        let id = list.instance_id.clone();
        spawn_core_blocking(
            cx,
            move |core| {
                core.instances.get(&id)?;
                Ok(Self::load(&core.paths, &id))
            },
            move |this, items, cx| {
                let list = this.list();
                if list.ticket == ticket {
                    list.items = Some(items.unwrap_or_default());
                    cx.notify();
                }
            },
        );
    }

    fn trash(&mut self, name: String, cx: &mut Context<Self>) {
        let list = self.list();
        if !list.is_armed(&name) {
            list.armed = Some(name);
            cx.notify();
            return;
        }
        list.armed = None;
        let id = list.instance_id.clone();
        let label = name.clone();
        spawn_core_blocking(
            cx,
            move |core| {
                core.tasks.ensure_idle(&id)?;
                let path = core.library_item_path(&id, Self::FOLDER, &name)?;
                files::stage_trash(core.paths.root(), &path)
            },
            move |this, result, cx| {
                let store = AppStore::of(cx);
                match result {
                    Ok(ticket) => store.notify_trashed(
                        &label.clone(),
                        UndoPayload::LibraryItem { label, ticket },
                        cx,
                    ),
                    Err(err) => store.report(&err, cx),
                }
                this.reload(cx);
            },
        );
    }

    fn ensure_image(&mut self, path: &Path, size: u32, nearest: bool, cx: &mut Context<Self>) {
        let key = image_key(path, size);
        if cached_local_image(&key).is_some() || !self.list().pending_images.insert(key.clone()) {
            return;
        }
        let path = path.to_path_buf();
        let runtime = AppStore::of(cx).bridge.runtime.clone();
        cx.spawn(async move |this, cx| {
            let _ = runtime
                .spawn(async move { load_local_image(&path, size, nearest).await })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.list().pending_images.remove(&key);
                cx.notify();
            });
        })
        .detach();
    }
}

pub fn image_key(path: &Path, size: u32) -> String {
    format!("{}@{size}", path.display())
}
