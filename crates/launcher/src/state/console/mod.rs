mod logcolor;

use std::collections::VecDeque;
use std::ops::Range;
use std::sync::Arc;

use cobble_core::console::{ConsoleLine, Level};
use gpui::{
    AnyWindowHandle, Context, EventEmitter, FontWeight, HighlightStyle, SharedString, Task, rgba,
};

use crate::i18n::format::clock_time;
use crate::state::console::logcolor::colorize;
use crate::state::store::AppStore;

const CAPACITY: usize = 6000;

type StyledLine = (SharedString, Vec<(Range<usize>, HighlightStyle)>);

#[derive(Clone)]
pub struct PreparedLine {
    pub id: u64,
    pub level: Level,
    pub source: String,
    pub message: SharedString,
    pub formatted_time: SharedString,
    pub styled: Option<StyledLine>,
}

impl PreparedLine {
    fn from_core(line: ConsoleLine) -> Self {
        let formatted_time: SharedString = line
            .timestamp
            .map(clock_time)
            .or(line.time)
            .unwrap_or_default()
            .into();
        let styled = colorize(&line.message).map(|parts| {
            let mut plain = String::with_capacity(line.message.len());
            let mut highlights = Vec::new();
            for seg in parts {
                let start = plain.len();
                plain.push_str(&seg.text);
                let end = plain.len();
                if end > start && (seg.color.is_some() || seg.bold) {
                    highlights.push((
                        start..end,
                        HighlightStyle {
                            color: seg.color.map(|c| rgba(c).into()),
                            font_weight: seg.bold.then_some(FontWeight::SEMIBOLD),
                            ..Default::default()
                        },
                    ));
                }
            }
            (plain.into(), highlights)
        });
        Self {
            id: line.id,
            level: line.level,
            source: line.source,
            message: line.message.into(),
            formatted_time,
            styled,
        }
    }

    pub fn matches(&self, needle_lower: &str) -> bool {
        contains_ci(&self.source, needle_lower) || contains_ci(&self.message, needle_lower)
    }
}

fn contains_ci(haystack: &str, needle_lower: &str) -> bool {
    if needle_lower.is_ascii() && haystack.is_ascii() {
        let nb = needle_lower.as_bytes();
        haystack
            .as_bytes()
            .windows(nb.len())
            .any(|w| w.eq_ignore_ascii_case(nb))
    } else {
        haystack.to_lowercase().contains(needle_lower)
    }
}

#[derive(Default)]
pub struct ConsoleState {
    pub target: String,
    pub lines: VecDeque<Arc<PreparedLine>>,
    pub error_count: usize,
    pub warn_count: usize,
    pub version: u64,
    pub window: Option<AnyWindowHandle>,
    pub opening: Option<Task<()>>,
}

pub struct OpenConsole {
    pub instance_id: String,
    pub errors_only: bool,
}

impl EventEmitter<OpenConsole> for ConsoleState {}

impl ConsoleState {
    pub fn watch(&mut self, id: String, cx: &mut Context<Self>) {
        AppStore::of(cx).bridge.core.console.set_target(id.clone());
        self.load(id, cx);
    }

    pub fn load(&mut self, id: String, cx: &mut Context<Self>) {
        self.target = id.clone();
        let loaded = if id.is_empty() {
            Vec::new()
        } else {
            AppStore::of(cx).bridge.core.console.lines(&id)
        };
        let skip = loaded.len().saturating_sub(CAPACITY);
        self.lines.clear();
        self.error_count = 0;
        self.warn_count = 0;
        for raw in loaded.into_iter().skip(skip) {
            match raw.level {
                Level::Error => self.error_count += 1,
                Level::Warn => self.warn_count += 1,
                _ => {}
            }
            self.lines.push_back(Arc::new(PreparedLine::from_core(raw)));
        }
        self.version = self.version.wrapping_add(1);
        cx.notify();
    }

    pub fn append_lines(
        &mut self,
        instance: &str,
        incoming: Vec<ConsoleLine>,
        cx: &mut Context<Self>,
    ) {
        if instance != self.target || incoming.is_empty() {
            return;
        }
        for raw in incoming {
            match raw.level {
                Level::Error => self.error_count += 1,
                Level::Warn => self.warn_count += 1,
                _ => {}
            }
            self.lines.push_back(Arc::new(PreparedLine::from_core(raw)));
        }
        while self.lines.len() > CAPACITY {
            if let Some(old) = self.lines.pop_front() {
                match old.level {
                    Level::Error => self.error_count = self.error_count.saturating_sub(1),
                    Level::Warn => self.warn_count = self.warn_count.saturating_sub(1),
                    _ => {}
                }
            }
        }
        self.version = self.version.wrapping_add(1);
        cx.notify();
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.lines.clear();
        self.error_count = 0;
        self.warn_count = 0;
        if !self.target.is_empty() {
            AppStore::of(cx).bridge.core.console.clear(&self.target);
        }
        self.version = self.version.wrapping_add(1);
        cx.notify();
    }
}
