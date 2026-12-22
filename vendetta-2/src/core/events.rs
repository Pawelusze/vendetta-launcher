use crate::core::console::ConsoleLine;
use crate::core::runner::TaskState;
use crate::core::settings::Settings;

#[derive(Clone, Debug)]
pub enum CoreEvent {
    TaskState {
        instance: String,
        state: TaskState,
    },
    ConsoleLines {
        instance: String,
        lines: Vec<ConsoleLine>,
    },
    ConsoleTarget {
        instance: String,
    },
    SettingsChanged(Settings),
    ContentProgress {
        project_id: String,
        done: u64,
        total: u64,
    },
    OpenConsole {
        instance: String,
    },
    MinimizeMain,
    RestoreMain,
}
