use std::time::Duration;

use cobble_core::instances::files::{UndoTicket, commit_trash, restore_trash};
use cobble_core::instances::{ContentRecord, Instance};
use gpui::{App, Context, Task};

use crate::i18n::{error_detail_message, tr_fmt};
use crate::state::store::AppStore;

const AUTO_HIDE_INFO: Duration = Duration::from_secs(5);
const AUTO_HIDE_UNDO: Duration = Duration::from_secs(10);
const AUTO_HIDE_ERROR: Duration = Duration::from_secs(8);
const MAX_VISIBLE: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeKind {
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Clone, Debug)]
pub enum UndoPayload {
    Instance {
        instance: Box<Instance>,
        ticket: UndoTicket,
    },
    Content {
        instance_id: String,
        label: String,
        record: Option<ContentRecord>,
        ticket: UndoTicket,
    },
    LibraryItem {
        label: String,
        ticket: UndoTicket,
    },
}

impl UndoPayload {
    pub fn ticket(&self) -> &UndoTicket {
        match self {
            Self::Instance { ticket, .. }
            | Self::Content { ticket, .. }
            | Self::LibraryItem { ticket, .. } => ticket,
        }
    }

    pub fn label(&self) -> &str {
        match self {
            Self::Instance { instance, .. } => &instance.name,
            Self::Content { label, .. } | Self::LibraryItem { label, .. } => label,
        }
    }
}

#[derive(Clone, Debug)]
pub enum NoticeActionKind {
    OpenSettings,
    OpenProfiles,
    OpenConsoleErrors(String),
    RetryVersions,
    RetryPlay(String),
    PlayOffline(String),
    CopyCommand(String),
    Undo(Box<UndoPayload>),
}

#[derive(Clone, Debug)]
pub struct NoticeAction {
    pub label: String,
    pub kind: NoticeActionKind,
}

#[derive(Clone, Debug)]
pub struct Notice {
    pub id: u64,
    pub kind: NoticeKind,
    pub text: String,
    pub action: Option<NoticeAction>,
    pub secondary_action: Option<NoticeAction>,
}

struct NoticeSlot {
    notice: Notice,
    _timer: Option<Task<()>>,
}

#[derive(Default)]
pub struct NoticeState {
    slots: Vec<NoticeSlot>,
    next_id: u64,
}

impl NoticeState {
    pub fn items(&self) -> Vec<Notice> {
        self.slots.iter().map(|s| s.notice.clone()).collect()
    }

    pub fn show(
        &mut self,
        text: impl Into<String>,
        action: Option<NoticeAction>,
        cx: &mut Context<Self>,
    ) {
        self.push(NoticeKind::Error, text, action, None, false, cx);
    }

    pub fn show_info(&mut self, text: impl Into<String>, cx: &mut Context<Self>) -> u64 {
        self.push(NoticeKind::Info, text, None, None, false, cx)
    }

    pub fn show_progress(&mut self, text: impl Into<String>, cx: &mut Context<Self>) -> u64 {
        self.push(NoticeKind::Info, text, None, None, true, cx)
    }

    pub fn show_success(
        &mut self,
        text: impl Into<String>,
        action: Option<NoticeAction>,
        cx: &mut Context<Self>,
    ) -> u64 {
        self.push(NoticeKind::Success, text, action, None, false, cx)
    }

    pub fn show_warning(
        &mut self,
        text: impl Into<String>,
        action: Option<NoticeAction>,
        cx: &mut Context<Self>,
    ) -> u64 {
        self.push(NoticeKind::Warning, text, action, None, false, cx)
    }

    pub fn show_error_actions(
        &mut self,
        text: impl Into<String>,
        action: Option<NoticeAction>,
        secondary_action: Option<NoticeAction>,
        cx: &mut Context<Self>,
    ) -> u64 {
        self.push(NoticeKind::Error, text, action, secondary_action, false, cx)
    }

    pub fn show_undo(
        &mut self,
        text: impl Into<String>,
        undo_label: impl Into<String>,
        payload: UndoPayload,
        cx: &mut Context<Self>,
    ) -> u64 {
        let action = NoticeAction {
            label: undo_label.into(),
            kind: NoticeActionKind::Undo(Box::new(payload)),
        };
        self.push(NoticeKind::Info, text, Some(action), None, false, cx)
    }

    pub fn push(
        &mut self,
        kind: NoticeKind,
        text: impl Into<String>,
        action: Option<NoticeAction>,
        secondary_action: Option<NoticeAction>,
        persistent: bool,
        cx: &mut Context<Self>,
    ) -> u64 {
        self.next_id = self.next_id.wrapping_add(1);
        let id = self.next_id;
        let is_undo = matches!(
            action.as_ref().map(|a| &a.kind),
            Some(NoticeActionKind::Undo(_))
        );
        let auto_hide_dur = if persistent {
            None
        } else if is_undo {
            Some(AUTO_HIDE_UNDO)
        } else if action.is_some() || secondary_action.is_some() {
            None
        } else {
            match kind {
                NoticeKind::Error | NoticeKind::Warning => Some(AUTO_HIDE_ERROR),
                NoticeKind::Info | NoticeKind::Success => Some(AUTO_HIDE_INFO),
            }
        };

        let timer = auto_hide_dur.map(|dur| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(dur).await;
                let _ = this.update(cx, |state, cx| {
                    state.dismiss_id(id, cx);
                });
            })
        });

        self.slots.push(NoticeSlot {
            notice: Notice {
                id,
                kind,
                text: text.into(),
                action,
                secondary_action,
            },
            _timer: timer,
        });

        while self.slots.len() > MAX_VISIBLE {
            let evicted = self.slots.remove(0);
            flush_slot_undo(&evicted.notice);
        }
        cx.notify();
        id
    }

    pub fn dismiss(&mut self, cx: &mut Context<Self>) {
        for slot in self.slots.drain(..) {
            flush_slot_undo(&slot.notice);
        }
        cx.notify();
    }

    pub fn dismiss_id(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(pos) = self.slots.iter().position(|s| s.notice.id == id) {
            let removed = self.slots.remove(pos);
            flush_slot_undo(&removed.notice);
            cx.notify();
        }
    }

    pub fn take_undo(&mut self, id: u64, cx: &mut Context<Self>) -> Option<UndoPayload> {
        let pos = self.slots.iter().position(|s| s.notice.id == id)?;
        let removed = self.slots.remove(pos);
        cx.notify();
        if let Some(NoticeAction {
            kind: NoticeActionKind::Undo(payload),
            ..
        }) = removed.notice.action
        {
            Some(*payload)
        } else {
            None
        }
    }

    pub fn take_latest_undo(&mut self, cx: &mut Context<Self>) -> Option<UndoPayload> {
        let id = self.slots.iter().rev().find_map(|s| {
            matches!(
                s.notice.action.as_ref().map(|a| &a.kind),
                Some(NoticeActionKind::Undo(_))
            )
            .then_some(s.notice.id)
        })?;
        self.take_undo(id, cx)
    }
}

fn flush_slot_undo(notice: &Notice) {
    if let Some(NoticeAction {
        kind: NoticeActionKind::Undo(payload),
        ..
    }) = &notice.action
    {
        let ticket = payload.ticket().clone();
        std::thread::spawn(move || commit_trash(&ticket));
    }
}

pub fn execute_undo_payload(payload: UndoPayload, cx: &mut App) {
    let store = AppStore::of(cx);
    let lang = store.lang(cx);
    let label = payload.label().to_owned();
    let bridge = store.bridge;
    let instances = store.instances;
    let content = store.content;
    let notices = store.notices;

    match payload {
        UndoPayload::Instance { instance, ticket } => {
            let inst_clone = (*instance).clone();
            match bridge.core.instances.restore_deleted(inst_clone, &ticket) {
                Ok(restored) => {
                    let id = restored.id.clone();
                    instances.update(cx, |s, cx| {
                        s.add(restored, cx);
                        s.select(id, cx);
                    });
                    let msg = tr_fmt(lang, "notice.restored", &[("name", &label)]);
                    notices.update(cx, |n, cx| n.show_success(msg, None, cx));
                }
                Err(err) => {
                    let msg = error_detail_message(lang, err.code(), &err.to_string());
                    notices.update(cx, |n, cx| n.show(msg, None, cx));
                }
            }
        }
        UndoPayload::Content {
            instance_id,
            record,
            ticket,
            ..
        } => match bridge
            .core
            .instances
            .restore_content(&instance_id, record, &ticket)
        {
            Ok(updated) => {
                instances.update(cx, |s, cx| s.replace(updated, cx));
                content.update(cx, |c, cx| c.refresh(instance_id, cx));
                let msg = tr_fmt(lang, "notice.restored", &[("name", &label)]);
                notices.update(cx, |n, cx| n.show_success(msg, None, cx));
            }
            Err(err) => {
                let msg = error_detail_message(lang, err.code(), &err.to_string());
                notices.update(cx, |n, cx| n.show(msg, None, cx));
            }
        },
        UndoPayload::LibraryItem { ticket, .. } => match restore_trash(&ticket) {
            Ok(()) => {
                instances.update(cx, |_, cx| cx.notify());
                let msg = tr_fmt(lang, "notice.restored", &[("name", &label)]);
                notices.update(cx, |n, cx| n.show_success(msg, None, cx));
            }
            Err(err) => {
                let msg = error_detail_message(lang, err.code(), &err.to_string());
                notices.update(cx, |n, cx| n.show(msg, None, cx));
            }
        },
    }
}
