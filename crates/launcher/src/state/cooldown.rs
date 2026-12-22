use std::collections::HashMap;
use std::time::{Duration, Instant};

const WINDOW: Duration = Duration::from_millis(600);

#[derive(Default)]
pub struct Cooldowns {
    stamps: HashMap<String, Instant>,
}

impl Cooldowns {
    pub fn allow(&mut self, key: impl Into<String>) -> bool {
        let key = key.into();
        let now = Instant::now();
        if let Some(last) = self.stamps.get(&key)
            && now.duration_since(*last) < WINDOW
        {
            return false;
        }
        self.stamps.insert(key, now);
        true
    }

    pub fn reset(&mut self, key: &str) {
        self.stamps.remove(key);
    }
}
