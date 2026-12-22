mod parser;
mod redact;

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt, SeekFrom};
use tokio::time::sleep;
use tokio_util::sync::CancellationToken;

pub use parser::Level;
use parser::LogParser;

use crate::events::{ConsoleWatchCheck, CoreEvent, EventSink};

const CAPACITY: usize = 6000;
const POLL_INTERVAL: Duration = Duration::from_millis(120);
const IDLE_POLL_INTERVAL: Duration = Duration::from_millis(960);
const MAX_TICK_READ: u64 = 256 * 1024;
const MAX_EMIT_LINES: usize = 250;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsoleLine {
    pub id: u64,
    pub timestamp: Option<u64>,
    pub time: Option<String>,
    pub level: Level,
    pub source: String,
    pub message: String,
}

#[derive(Default)]
struct LogTail {
    file: Option<File>,
    offset: u64,
    partial: Vec<u8>,
    parser: LogParser,
}

impl LogTail {
    async fn read_into_partial(&mut self, path: &Path) -> Option<usize> {
        if self.file.is_none() {
            self.file = Some(File::open(path).await.ok()?);
        }
        let file = self.file.as_mut()?;
        let Ok(meta) = file.metadata().await else {
            self.file = None;
            return None;
        };
        if meta.len() < self.offset {
            self.offset = 0;
            self.partial.clear();
            if file.seek(SeekFrom::Start(0)).await.is_err() {
                self.file = None;
                return None;
            }
        }
        if meta.len() == self.offset {
            return None;
        }
        let pending = (meta.len() - self.offset).min(MAX_TICK_READ);
        let before = self.partial.len();
        self.partial.reserve(usize::try_from(pending).unwrap_or(0));
        let Ok(read) = file
            .take(MAX_TICK_READ)
            .read_to_end(&mut self.partial)
            .await
        else {
            self.partial.truncate(before);
            self.file = None;
            return None;
        };
        if read == 0 {
            return None;
        }
        self.offset += u64::try_from(read).unwrap_or(u64::MAX);
        Some(
            self.partial
                .iter()
                .rposition(|byte| *byte == b'\n')
                .map_or(0, |pos| pos + 1),
        )
    }
}

pub struct Console {
    events: EventSink,
    console_open: ConsoleWatchCheck,
    buffers: Mutex<HashMap<String, VecDeque<ConsoleLine>>>,
    target: Mutex<Option<String>>,
    secrets: Mutex<HashMap<String, String>>,
    next_id: AtomicU64,
}

impl Console {
    pub fn new(events: EventSink, console_open: ConsoleWatchCheck) -> Self {
        Self {
            events,
            console_open,
            buffers: Mutex::default(),
            target: Mutex::default(),
            secrets: Mutex::default(),
            next_id: AtomicU64::new(1),
        }
    }

    pub fn target(&self) -> Option<String> {
        self.target.lock().expect("console target lock").clone()
    }

    pub fn set_target(&self, instance: String) {
        *self.target.lock().expect("console target lock") = Some(instance);
    }

    pub fn lines(&self, instance: &str) -> Vec<ConsoleLine> {
        self.buffers
            .lock()
            .expect("console lock")
            .get(instance)
            .map(|buffer| buffer.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn clear(&self, instance: &str) {
        self.buffers.lock().expect("console lock").remove(instance);
    }

    pub fn protect(&self, instance: &str, secret: &str) {
        self.secrets
            .lock()
            .expect("console secrets lock")
            .insert(instance.to_owned(), secret.to_owned());
    }

    pub fn unprotect(&self, instance: &str) {
        self.secrets
            .lock()
            .expect("console secrets lock")
            .remove(instance);
    }

    pub fn forget(&self, instance: &str) {
        self.clear(instance);
        self.unprotect(instance);
    }

    pub fn reset(&self, instance: &str) {
        self.clear(instance);
        if self.is_watching(instance) {
            (self.events)(CoreEvent::ConsoleTarget {
                instance: instance.to_owned(),
            });
        }
    }

    pub async fn follow(self: Arc<Self>, instance: String, path: PathBuf, stop: CancellationToken) {
        let mut tail = LogTail::default();
        let mut wait = POLL_INTERVAL;
        loop {
            let last_pass = stop.is_cancelled();
            let grew = match tail.read_into_partial(&path).await {
                Some(complete_len) => {
                    if complete_len > 0 {
                        let text = String::from_utf8_lossy(&tail.partial[..complete_len]);
                        self.ingest(&instance, &mut tail.parser, &text);
                        drop(text);
                        tail.partial.drain(..complete_len);
                    }
                    true
                }
                None => false,
            };
            if last_pass {
                if !grew {
                    return;
                }
                continue;
            }
            wait = if grew {
                POLL_INTERVAL
            } else {
                (wait * 2).min(IDLE_POLL_INTERVAL)
            };
            tokio::select! {
                () = sleep(wait) => {}
                () = stop.cancelled() => {}
            }
        }
    }

    fn ingest(&self, instance: &str, parser: &mut LogParser, text: &str) {
        let secret = self
            .secrets
            .lock()
            .expect("console secrets lock")
            .get(instance)
            .cloned();
        let lines: Vec<ConsoleLine> = text
            .lines()
            .filter_map(|line| parser.feed(line))
            .map(|entry| ConsoleLine {
                id: self.next_id.fetch_add(1, Ordering::Relaxed),
                timestamp: entry.timestamp,
                time: entry.time,
                level: entry.level,
                source: entry.source,
                message: redact::scrub(secret.as_deref(), entry.message),
            })
            .collect();
        if lines.is_empty() {
            return;
        }
        let watching = self.is_watching(instance);
        {
            let mut buffers = self.buffers.lock().expect("console lock");
            let buffer = buffers.entry(instance.to_owned()).or_default();
            if watching {
                buffer.extend(lines.iter().cloned());
            } else {
                buffer.extend(lines);
                let excess = buffer.len().saturating_sub(CAPACITY);
                buffer.drain(..excess);
                return;
            }
            let excess = buffer.len().saturating_sub(CAPACITY);
            buffer.drain(..excess);
        }
        for batch in lines.chunks(MAX_EMIT_LINES) {
            (self.events)(CoreEvent::ConsoleLines {
                instance: instance.to_owned(),
                lines: batch.to_vec(),
            });
        }
    }

    fn is_watching(&self, instance: &str) -> bool {
        self.target().as_deref() == Some(instance) && (self.console_open)()
    }
}
