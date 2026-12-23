use std::time::Instant;

use cobble_core::catalog::{SearchHit, Update};
use cobble_core::instances::{ContentItem, ContentKind};
use gpui::{
    AnyElement, Context, Entity, FontWeight, InteractiveElement, IntoElement, MouseButton,
    ParentElement, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
    rgba,
};

use super::ContentTabView;
use super::actions::{GuardAction, PendingGuard};
use super::filters::{side_tag, single_line};
use crate::anim;
use crate::features::instance::content_menu::ContentMenuState;
use crate::features::instance::icon::instance_icon_el;
use crate::features::instance::install_button::render_install_button;
use crate::i18n::{Language, tr, tr_fmt};
use crate::state::store::AppStore;
use crate::theme;
use crate::ui::button::Button;
use crate::ui::icon::icon;

#[derive(Clone, Copy)]
pub(super) struct RowContext {
    pub(super) locked: bool,
    pub(super) selected: bool,
    pub(super) lang: Language,
}

impl ContentTabView {
    pub(super) fn render_installed_row(
        &self,
        idx: usize,
        item: &ContentItem,
        update: Option<&Update>,
        row_ctx: RowContext,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let RowContext {
            locked,
            selected,
            lang,
        } = row_ctx;
        let is_updating = self.updating.contains(&item.file);
        let disabled = !item.enabled;
        let item_menu = item.clone();
        let item_toggle = item.clone();
        let item_remove = item.clone();

        let mut row = content_row_shell(("inst-item", idx), selected)
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &gpui::MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.item_menu = Some(ContentMenuState {
                        item: item_menu.clone(),
                        position: ev.position,
                        armed: false,
                    });
                    cx.notify();
                }),
            )
            .child(
                div()
                    .when(disabled, |el| el.opacity(0.42))
                    .child(instance_icon_el(&item.file, item.icon.as_deref(), 34.0)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .when(disabled, |el| el.opacity(0.42))
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme::text())
                            .truncate()
                            .child(item.title.clone()),
                    ),
            );

        if let Some(upd) = update {
            let pair = (item.file.clone(), upd.version_id.clone());
            let view = cx.entity().clone();
            row = row.child(
                Button::outline(("upd-one", idx), tr(lang, "updates.one"))
                    .small()
                    .disabled(locked || is_updating)
                    .on_click(move |_, cx| {
                        view.update(cx, |v, cx| v.update_items(vec![pair.clone()], cx));
                    }),
            );
        }

        let knob_left = if item.enabled { 16.0 } else { 2.0 };
        let mut toggle_switch = div()
            .id(("ct-sw", idx))
            .relative()
            .w(px(34.0))
            .h(px(20.0))
            .flex_none()
            .rounded(px(6.0))
            .bg(if item.enabled {
                theme::accent()
            } else {
                rgba(0xffffff29).into()
            })
            .when(locked, |el| el.opacity(0.45))
            .child(
                div()
                    .absolute()
                    .top(px(2.0))
                    .left(px(knob_left))
                    .size(px(16.0))
                    .rounded(px(4.0))
                    .bg(if item.enabled {
                        theme::on_accent()
                    } else {
                        theme::text()
                    }),
            );
        if !locked {
            toggle_switch = toggle_switch.on_click(cx.listener(move |this, _, _, cx| {
                this.guarded(&item_toggle, GuardAction::Toggle, cx);
            }));
        }

        let mut remove_btn = div()
            .id(("ct-rem", idx))
            .size(px(30.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(theme::r_s())
            .text_color(theme::faint())
            .when(locked, |el| el.opacity(0.4))
            .when(!locked, |el| {
                el.hover(|s| s.bg(rgba(0xf8717124)).text_color(theme::danger()))
            })
            .child(icon("icons/close.svg", px(12.5)));
        if !locked {
            remove_btn = remove_btn.on_click(cx.listener(move |this, _, _, cx| {
                this.guarded(&item_remove, GuardAction::Remove, cx);
            }));
        }

        row.child(toggle_switch)
            .child(remove_btn)
            .into_any_element()
    }

    pub(super) fn render_browse_row(
        &self,
        idx: usize,
        hit: &SearchHit,
        instance_id: &str,
        row_ctx: RowContext,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let RowContext {
            locked,
            selected,
            lang,
        } = row_ctx;
        let store = AppStore::of(cx);
        let tag = (self.kind == ContentKind::Mod)
            .then(|| side_tag(hit))
            .flatten();
        let busy = store.content.read(cx).is_installing(&hit.project_id);
        let progress = store.content.read(cx).progress_of(&hit.project_id);
        let project_id = hit.project_id.clone();
        let target_id = instance_id.to_owned();

        content_row_shell(("ct-hit", idx), selected)
            .child(instance_icon_el(
                &hit.project_id,
                hit.icon_url.as_deref(),
                34.0,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(7.0))
                            .min_w_0()
                            .child(
                                div()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme::text())
                                    .truncate()
                                    .child(hit.title.clone()),
                            )
                            .when_some(tag, |el, key| {
                                el.child(
                                    div()
                                        .flex_none()
                                        .px(px(7.0))
                                        .py(px(1.0))
                                        .rounded(theme::r_pill())
                                        .bg(theme::raised())
                                        .border_1()
                                        .border_color(theme::edge())
                                        .text_color(theme::muted())
                                        .text_size(px(theme::SIZE_XS))
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(tr(lang, key)),
                                )
                            }),
                    )
                    .child(
                        div()
                            .text_color(theme::muted())
                            .text_size(px(theme::SIZE_SM))
                            .truncate()
                            .child(single_line(&hit.description)),
                    ),
            )
            .child(render_install_button(
                ("ct-add", idx),
                busy,
                progress,
                locked,
                self.spin_origin,
                window,
                move |_, cx| {
                    AppStore::of(cx).install_content(
                        target_id.clone(),
                        project_id.clone(),
                        None,
                        cx,
                    );
                },
            ))
            .into_any_element()
    }
}

pub(super) fn render_guard_banner(
    idx: usize,
    guard: &PendingGuard,
    lang: Language,
    view: Entity<ContentTabView>,
) -> AnyElement {
    let file_act = guard.file.clone();
    let act = guard.action;
    let cancel_view = view.clone();
    div()
        .w_full()
        .my(px(6.0))
        .py(px(10.0))
        .pl(px(14.0))
        .pr(px(12.0))
        .flex()
        .items_center()
        .gap(px(10.0))
        .rounded(theme::r_m())
        .bg(theme::well())
        .border_1()
        .border_color(theme::edge())
        .text_size(px(theme::SIZE_MD))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_color(theme::warning())
                .child(tr_fmt(
                    lang,
                    "dependents.notice",
                    &[("names", &guard.names.join(", "))],
                )),
        )
        .child(
            Button::outline(("dep-cancel", idx), tr(lang, "common.cancel"))
                .small()
                .on_click(move |_, cx| {
                    cancel_view.update(cx, |v, cx| {
                        v.pending_guard = None;
                        cx.notify();
                    });
                }),
        )
        .child(
            Button::outline(("dep-confirm", idx), tr(lang, "dependents.confirm"))
                .small()
                .danger(false)
                .on_click(move |_, cx| {
                    view.update(cx, |v, cx| v.run_action(file_act.clone(), act, cx));
                }),
        )
        .into_any_element()
}

pub(super) fn render_skeleton_rows(spin_origin: Instant, window: &mut Window) -> Vec<AnyElement> {
    let reduced = anim::reduced_motion();
    let elapsed = spin_origin.elapsed().as_secs_f32();
    if !reduced && window.is_window_active() {
        window.request_animation_frame();
    }
    (0..4usize)
        .map(|i| {
            let opacity = if reduced {
                0.7
            } else {
                let phase = ((elapsed - i as f32 * 0.09) / 1.2) * std::f32::consts::TAU;
                0.45 + 0.55 * (phase.sin() * 0.5 + 0.5)
            };
            div()
                .w_full()
                .min_h(px(46.0))
                .py(px(5.0))
                .flex()
                .items_center()
                .gap(px(11.0))
                .opacity(opacity)
                .child(
                    div()
                        .size(px(34.0))
                        .flex_none()
                        .rounded(theme::r_s())
                        .bg(theme::raised_hover()),
                )
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .w(gpui::relative(0.62))
                                .h(px(10.0))
                                .rounded(theme::r_s())
                                .bg(theme::raised_hover()),
                        )
                        .child(
                            div()
                                .w(gpui::relative(0.88))
                                .h(px(8.0))
                                .rounded(theme::r_s())
                                .bg(theme::raised()),
                        ),
                )
                .into_any_element()
        })
        .collect()
}

pub(super) fn content_row_shell(
    id: (&'static str, usize),
    selected: bool,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .w_full()
        .flex_none()
        .min_h(px(46.0))
        .py(px(5.0))
        .px(px(4.0))
        .overflow_hidden()
        .rounded(theme::r_s())
        .when(selected, |el| {
            el.bg(rgba(0xffffff12))
                .border_1()
                .border_color(theme::edge_focus())
        })
        .flex()
        .items_center()
        .gap(px(11.0))
}
