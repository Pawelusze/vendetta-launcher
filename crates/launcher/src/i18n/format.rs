use cobble_core::auth::Account;
use cobble_core::game::loader::LoaderKind;
use cobble_core::runner::TaskState;

use crate::i18n::{Language, tr};

const SECOND_MS: u64 = 1_000;
const MINUTE_MS: u64 = 60 * SECOND_MS;
const HOUR_MS: u64 = 60 * MINUTE_MS;

fn format_float(lang: Language, value: f64, max_decimals: usize) -> String {
    let raw = format!("{value:.max_decimals$}");
    let trimmed = if raw.contains('.') {
        raw.trim_end_matches('0').trim_end_matches('.')
    } else {
        raw.as_str()
    };
    if lang == Language::Pl {
        trimmed.replace('.', ",")
    } else {
        trimmed.to_owned()
    }
}

pub fn decimal(lang: Language, value: f64) -> String {
    format_float(lang, value, 1)
}

pub fn gigabytes(lang: Language, megabytes: f64) -> String {
    format_float(lang, megabytes / 1024.0, 2)
}

pub fn compact_number(lang: Language, value: u64) -> String {
    let f = value as f64;
    if value >= 1_000_000_000 {
        let suffix = if lang == Language::Pl { " mld" } else { "B" };
        format!("{}{suffix}", format_float(lang, f / 1e9, 1))
    } else if value >= 1_000_000 {
        let suffix = if lang == Language::Pl { " mln" } else { "M" };
        format!("{}{suffix}", format_float(lang, f / 1e6, 1))
    } else if value >= 1_000 {
        let suffix = if lang == Language::Pl { " tys." } else { "K" };
        format!("{}{suffix}", format_float(lang, f / 1e3, 1))
    } else {
        value.to_string()
    }
}

pub fn play_time(elapsed_ms: u64) -> String {
    let hours = elapsed_ms / HOUR_MS;
    let minutes = elapsed_ms / MINUTE_MS;
    if hours > 0 {
        return format!("{hours}h {}m", minutes % 60);
    }
    let seconds = elapsed_ms / SECOND_MS;
    if minutes > 0 {
        format!("{minutes}m {}s", seconds % 60)
    } else {
        format!("{seconds}s")
    }
}

pub fn until_next_change(elapsed_ms: u64) -> u64 {
    let step = if elapsed_ms < HOUR_MS {
        SECOND_MS
    } else {
        MINUTE_MS
    };
    step - (elapsed_ms % step)
}

pub fn task_label(lang: Language, task: &TaskState, progress: Option<f32>) -> String {
    match task {
        TaskState::Preparing => tr(lang, "task.preparing").to_owned(),
        TaskState::Downloading { done, total } => {
            let pct = (progress.unwrap_or(0.0) * 100.0).floor() as u32;
            if *total >= 1024 * 1024 {
                let done_mb = *done as f64 / (1024.0 * 1024.0);
                let total_mb = *total as f64 / (1024.0 * 1024.0);
                format!("{pct}% · {done_mb:.1}/{total_mb:.1} MB")
            } else if *total > 0 {
                format!("{pct}% · {done}/{total}")
            } else {
                format!("{pct}%")
            }
        }
        TaskState::Starting => tr(lang, "task.starting").to_owned(),
        TaskState::Running { .. } => tr(lang, "task.running").to_owned(),
        TaskState::Idle | TaskState::Failed { .. } => String::new(),
    }
}

pub fn loader_name(kind: LoaderKind) -> &'static str {
    match kind {
        LoaderKind::Fabric => "Fabric",
        LoaderKind::Quilt => "Quilt",
        LoaderKind::Neoforge => "NeoForge",
        LoaderKind::Forge => "Forge",
    }
}

pub fn account_kind(lang: Language, account: &Account, has_game_account: bool) -> &'static str {
    if account.demo {
        if has_game_account {
            tr(lang, "account.offline")
        } else {
            "Demo"
        }
    } else {
        "Microsoft"
    }
}

#[cfg(unix)]
fn local_time(secs: libc::time_t) -> Option<libc::tm> {
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let filled = unsafe { !libc::localtime_r(&secs, &mut tm).is_null() };
    filled.then_some(tm)
}

#[cfg(windows)]
fn local_time(secs: libc::time_t) -> Option<libc::tm> {
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let filled = unsafe { libc::localtime_s(&mut tm, &secs) == 0 };
    filled.then_some(tm)
}

pub fn clock_time(timestamp_ms: u64) -> String {
    if let Some(tm) = local_time((timestamp_ms / 1000) as libc::time_t) {
        format!("{:02}:{:02}:{:02}", tm.tm_hour, tm.tm_min, tm.tm_sec)
    } else {
        let day_secs = (timestamp_ms / 1000) % 86_400;
        let h = day_secs / 3600;
        let m = (day_secs % 3600) / 60;
        let s = day_secs % 60;
        format!("{h:02}:{m:02}:{s:02}")
    }
}
