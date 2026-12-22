use std::sync::Arc;

use crate::console::ConsoleLine;
use crate::runner::TaskState;
use crate::settings::Settings;

#[derive(Clone, Debug)]
pub enum CoreEvent {
    TaskState {
        instance: String,
        state: TaskState,
    },
    ContentProgress {
        project_id: String,
        done: u64,
        total: u64,
    },
    ConsoleLines {
        instance: String,
        lines: Vec<ConsoleLine>,
    },
    ConsoleTarget {
        instance: String,
    },
    SettingsChanged(Settings),
    MinimizeLauncher,
    RestoreLauncher,
}

pub type EventSink = Arc<dyn Fn(CoreEvent) + Send + Sync>;
pub type ConsoleWatchCheck = Arc<dyn Fn() -> bool + Send + Sync>;
