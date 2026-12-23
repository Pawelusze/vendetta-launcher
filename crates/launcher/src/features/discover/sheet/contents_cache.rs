use std::collections::{HashMap, VecDeque};
use std::sync::{LazyLock, Mutex};

use cobble_core::catalog::PackEntry;

pub(super) const MAX_CONTENTS: usize = 30;

pub(super) struct PackContentsCache {
    order: VecDeque<String>,
    entries: HashMap<String, Vec<PackEntry>>,
}

impl PackContentsCache {
    pub(super) fn get(&self, id: &str) -> Option<Vec<PackEntry>> {
        self.entries.get(id).cloned()
    }

    pub(super) fn insert(&mut self, id: String, list: Vec<PackEntry>) {
        if !self.entries.contains_key(&id) {
            self.order.push_back(id.clone());
        }
        self.entries.insert(id, list);
        while self.entries.len() > MAX_CONTENTS {
            if let Some(old) = self.order.pop_front() {
                self.entries.remove(&old);
            }
        }
    }
}

pub(super) static CONTENTS_CACHE: LazyLock<Mutex<PackContentsCache>> = LazyLock::new(|| {
    Mutex::new(PackContentsCache {
        order: VecDeque::new(),
        entries: HashMap::new(),
    })
});
