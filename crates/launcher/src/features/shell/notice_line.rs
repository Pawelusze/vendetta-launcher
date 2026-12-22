use cobble_core::instances::files::restore_trash;
use gpui::{
    AnyElement, App, ClipboardItem, FontWeight, InteractiveElement, IntoElement, MouseButton,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, px, rgb, rgba,
};

use crate::i18n::{error_detail_message, tr, tr_fmt};
use crate::state::notices::{NoticeAction, NoticeActionKind, NoticeKind, UndoPayload};
use crate::state::store::AppStore;
use crate::theme;
use crate::ui::icon::icon;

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

fn render_action_btn(
    id: SharedString,
    notice_id: u64,
    action: NoticeAction,
    primary: bool,
) -> AnyElement {
    let kind = action.kind;
    div()
        .id(id)
        .flex_none()
        .px(px(8.0))
        .py(px(3.0))
        .rounded(theme::r_s())
        .text_color(if primary {
            theme::text()
        } else {
            theme::soft()
        })
        .text_size(px(theme::SIZE_MD))
        .font_weight(FontWeight::SEMIBOLD)
        .whitespace_nowrap()
        .hover(|s| s.bg(rgba(0xffffff14)).text_color(theme::text()))
        .on_click(move |_, _, cx| {
            let store = AppStore::of(cx);
            let lang = store.lang(cx);
            match &kind {
                NoticeActionKind::OpenSettings => {
                    store
                        .notices
                        .update(cx, |n, cx| n.dismiss_id(notice_id, cx));
                    store.ui.update(cx, |u, cx| {
                        u.open_settings();
                        cx.notify();
                    });
                }
                NoticeActionKind::OpenProfiles => {
                    store
                        .notices
                        .update(cx, |n, cx| n.dismiss_id(notice_id, cx));
                    store.ui.update(cx, |u, cx| {
                        u.profiles_open = true;
                        cx.notify();
                    });
                }
                NoticeActionKind::OpenConsoleErrors(instance_id) => {
                    store
                        .notices
                        .update(cx, |n, cx| n.dismiss_id(notice_id, cx));
                    store.open_console_errors(instance_id.clone(), cx);
                }
                NoticeActionKind::RetryVersions => {
                    store
                        .notices
                        .update(cx, |n, cx| n.dismiss_id(notice_id, cx));
                    store
                        .instances
                        .update(cx, |insts, cx| insts.ensure_catalog(cx));
                }
                NoticeActionKind::RetryPlay(instance_id) => {
                    store
                        .notices
                        .update(cx, |n, cx| n.dismiss_id(notice_id, cx));
                    let id = instance_id.clone();
                    store.instances.update(cx, |insts, cx| insts.play(id, cx));
                }
                NoticeActionKind::PlayOffline(instance_id) => {
                    store
                        .notices
                        .update(cx, |n, cx| n.dismiss_id(notice_id, cx));
                    let id = instance_id.clone();
                    store
                        .instances
                        .update(cx, |insts, cx| insts.play_offline(id, cx));
                }
                NoticeActionKind::CopyCommand(cmd) => {
                    cx.write_to_clipboard(ClipboardItem::new_string(cmd.clone()));
                    store.notices.update(cx, |n, cx| {
                        n.dismiss_id(notice_id, cx);
                        n.show_success(tr(lang, "notice.copiedCommand"), None, cx);
                    });
                }
                NoticeActionKind::Undo(_) => {
                    if let Some(payload) =
                        store.notices.update(cx, |n, cx| n.take_undo(notice_id, cx))
                    {
                        execute_undo_payload(payload, cx);
                    }
                }
            }
        })
        .child(action.label)
        .into_any_element()
}

pub fn render_notice_line(window: &Window, cx: &App) -> Option<AnyElement> {
    let items = AppStore::of(cx).notices.read(cx).items();
    if items.is_empty() {
        return None;
    }
    let vw = f32::from(window.viewport_size().width);
    let max_w = 480.0_f32.min((vw - 40.0).max(240.0));

    let mut stack = div()
        .absolute()
        .top(px(theme::NAVBAR_HEIGHT + 8.0))
        .left_0()
        .right_0()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(6.0));

    for notice in items {
        let notice_id = notice.id;

        let action_el = notice.action.map(|a| {
            render_action_btn(
                SharedString::from(format!("notice-act-{notice_id}")),
                notice_id,
                a,
                true,
            )
        });
        let secondary_el = notice.secondary_action.map(|a| {
            render_action_btn(
                SharedString::from(format!("notice-act2-{notice_id}")),
                notice_id,
                a,
                false,
            )
        });

        let border_col = match notice.kind {
            NoticeKind::Error => rgba(0xf871714d).into(),
            NoticeKind::Warning => rgba(0xfbbf2444).into(),
            NoticeKind::Success => rgba(0x4ade803d).into(),
            NoticeKind::Info => theme::edge_strong(),
        };

        let pill = div()
            .id(SharedString::from(format!("notice-line-{notice_id}")))
            .flex()
            .items_center()
            .gap(px(10.0))
            .max_w(px(max_w))
            .h(px(40.0))
            .pl(px(16.0))
            .pr(px(10.0))
            .rounded(theme::r_m())
            .bg(rgb(0x161618))
            .border_1()
            .border_color(border_col)
            .shadow(vec![theme::drop_shadow(12.0, 28.0, rgba(0x000000aa))])
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .text_color(if notice.kind == NoticeKind::Error {
                        theme::danger()
                    } else {
                        theme::text()
                    })
                    .text_size(px(theme::SIZE_MD))
                    .child(notice.text),
            )
            .when_some(secondary_el, |el, btn| el.child(btn))
            .when_some(action_el, |el, btn| el.child(btn))
            .child(
                div()
                    .id(SharedString::from(format!("notice-close-{notice_id}")))
                    .flex_none()
                    .size(px(22.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(theme::r_s())
                    .text_color(theme::muted())
                    .hover(|s| s.bg(rgba(0xffffff10)).text_color(theme::text()))
                    .on_click(move |_, _, cx| {
                        AppStore::of(cx)
                            .notices
                            .update(cx, |n, cx| n.dismiss_id(notice_id, cx));
                    })
                    .child(icon("icons/close.svg", px(12.0))),
            );

        stack = stack.child(pill);
    }

    Some(stack.into_any_element())
}
