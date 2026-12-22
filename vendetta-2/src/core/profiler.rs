use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::thread::available_parallelism;
use std::time::Instant;

use serde::Serialize;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
use tokio::task::spawn_blocking;

const BYTES_PER_MB: u64 = 1024 * 1024;

struct Game {
    pid: Pid,
    limit: u64,
    started: Instant,
    sampled: Instant,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sample {
    pub memory: u64,
    pub limit: u64,
    pub cpu: f32,
    pub uptime_ms: u64,
    pub disk_read: u64,
    pub disk_write: u64,
}

#[derive(Default)]
pub struct Profiler {
    system: Mutex<System>,
    games: Mutex<HashMap<String, Game>>,
}

impl Profiler {
    pub fn attach(&self, instance: &str, pid: u32, limit_mb: u32) {
        let now = Instant::now();
        self.games
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .insert(
                instance.to_owned(),
                Game {
                    pid: Pid::from_u32(pid),
                    limit: u64::from(limit_mb) * BYTES_PER_MB,
                    started: now,
                    sampled: now,
                },
            );
    }

    pub fn detach(&self, instance: &str) {
        self.games
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .remove(instance);
    }

    pub async fn sample_async(self: &Arc<Self>, instance: String) -> Option<Sample> {
        let profiler = Arc::clone(self);
        spawn_blocking(move || profiler.sample(&instance))
            .await
            .ok()
            .flatten()
    }

    pub fn sample(&self, instance: &str) -> Option<Sample> {
        let mut games = self
            .games
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let game = games.get_mut(instance)?;
        let mut system = self
            .system
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        system.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[game.pid]),
            true,
            ProcessRefreshKind::nothing()
                .with_cpu()
                .with_memory()
                .with_disk_usage(),
        );
        let process = system.process(game.pid)?;
        let seconds = game.sampled.elapsed().as_secs_f64().max(0.001);
        game.sampled = Instant::now();
        let cores = available_parallelism().map_or(1, usize::from) as f32;
        let disk = process.disk_usage();
        Some(Sample {
            memory: process.memory(),
            limit: game.limit,
            cpu: process.cpu_usage() / cores,
            uptime_ms: game.started.elapsed().as_millis() as u64,
            disk_read: (disk.read_bytes as f64 / seconds) as u64,
            disk_write: (disk.written_bytes as f64 / seconds) as u64,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_a_live_process_until_detached() {
        let profiler = Profiler::default();
        profiler.attach("test", std::process::id(), 1024);
        let sample = profiler.sample("test").unwrap();
        assert!(sample.memory > 0);
        assert_eq!(sample.limit, 1024 * BYTES_PER_MB);
        profiler.detach("test");
        assert!(profiler.sample("test").is_none());
    }
}
