use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use std::thread::available_parallelism;
use std::time::{Duration, Instant};

use serde::Serialize;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
use tokio::task::spawn_blocking;

const BYTES_PER_MB: u64 = 1024 * 1024;
static CPU_CORES: LazyLock<f32> = LazyLock::new(|| {
    let cores = available_parallelism().map_or(1, usize::from);
    f32::from(u16::try_from(cores).unwrap_or(u16::MAX))
});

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
        self.games.lock().expect("profiler lock").insert(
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
        self.games.lock().expect("profiler lock").remove(instance);
    }

    pub async fn sample_async(self: &Arc<Self>, instance: String) -> Option<Sample> {
        let profiler = Arc::clone(self);
        spawn_blocking(move || profiler.sample(&instance))
            .await
            .ok()
            .flatten()
    }

    pub fn sample(&self, instance: &str) -> Option<Sample> {
        let mut games = self.games.lock().expect("profiler lock");
        let game = games.get_mut(instance)?;
        let mut system = self.system.lock().expect("profiler lock");
        system.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[game.pid]),
            true,
            ProcessRefreshKind::nothing()
                .with_cpu()
                .with_memory()
                .with_disk_usage(),
        );
        let process = system.process(game.pid)?;
        let elapsed = game.sampled.elapsed();
        game.sampled = Instant::now();
        let disk = process.disk_usage();
        Some(Sample {
            memory: process.memory(),
            limit: game.limit,
            cpu: process.cpu_usage() / *CPU_CORES,
            uptime_ms: saturate(game.started.elapsed().as_millis()),
            disk_read: per_second(disk.read_bytes, elapsed),
            disk_write: per_second(disk.written_bytes, elapsed),
        })
    }
}

fn per_second(bytes: u64, elapsed: Duration) -> u64 {
    saturate(u128::from(bytes) * 1000 / elapsed.as_millis().max(1))
}

fn saturate(value: u128) -> u64 {
    u64::try_from(value).unwrap_or(u64::MAX)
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
