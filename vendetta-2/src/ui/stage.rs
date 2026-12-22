use crate::app::{LauncherApp, MainView};
use crate::ui::blocks::{GRASS, block_for};
use crate::ui::i18n::{format_bytes_gb, format_rate, tr};
use crate::ui::render3d::{SPRITE_FLOOR_BELOW, SPRITE_UNITS_H, SPRITE_UNITS_W};
use crate::ui::theme;
use crate::ui::widgets::{eyebrow, skin_avatar, svg_icon};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    ParentElement, ScrollDelta, ScrollWheelEvent, SharedString, StatefulInteractiveElement, Styled,
    StyledImage, Window, div, img, prelude::FluentBuilder, px, rgba,
};
use vendetta::core::{Instance, TaskState};

const FLOOR_LINE: f32 = 170.0;

pub fn render_stage(
    app: &LauncherApp,
    window: &mut Window,
    cx: &mut Context<LauncherApp>,
) -> AnyElement {
    let locale = app.locale();
    let selected = app.selected();
    let current_idx = selected
        .and_then(|s| app.instances.iter().position(|i| i.id == s.id))
        .unwrap_or(0);
    let viewport = window.viewport_size();
    let stage_w = f32::from(viewport.width).max(880.0);
    let stage_h = (f32::from(viewport.height) - 56.0).max(500.0);
    let unit = (stage_w * 0.2)
        .min((stage_h - 96.0) * 0.235)
        .clamp(104.0, 270.0);
    let panel_w = if app.drawer_open {
        (stage_w * 0.44).clamp(450.0, 480.0)
    } else if app.settings_open {
        440.0_f32.min(stage_w - 24.0)
    } else {
        0.0
    };
    let center_x = stage_w * 0.5 - panel_w * 0.5;

    let island_room = if panel_w > 0.0 {
        stage_w - panel_w - 56.0
    } else {
        stage_w - 480.0
    };

    div()
        .id("stage-root")
        .relative()
        .size_full()
        .overflow_hidden()
        .on_scroll_wheel(cx.listener(|this, event: &ScrollWheelEvent, _, cx| {
            let delta = match event.delta {
                ScrollDelta::Pixels(pt) => {
                    if pt.x.abs() > pt.y.abs() {
                        f32::from(pt.x)
                    } else {
                        f32::from(pt.y)
                    }
                }
                ScrollDelta::Lines(pt) => {
                    if pt.x.abs() > pt.y.abs() {
                        pt.x * 20.0
                    } else {
                        pt.y * 20.0
                    }
                }
            };
            if delta > 14.0 {
                this.step_instance(-1, cx);
            } else if delta < -14.0 {
                this.step_instance(1, cx);
            }
        }))
        .child(if app.instances.is_empty() {
            render_empty_hero(app, center_x, unit)
        } else {
            render_carousel(app, current_idx, center_x, unit, cx)
        })
        .child(render_footer(app, selected, locale, panel_w, island_room, cx))
        .into_any_element()
}

fn render_empty_hero(app: &LauncherApp, center_x: f32, unit: f32) -> AnyElement {
    let hero_img = app.stage_image_for("__hero__", GRASS, None, true);
    let div_w = SPRITE_UNITS_W * unit;
    let div_h = SPRITE_UNITS_H * unit;
    let div_left = center_x - div_w * 0.5;
    let div_bottom = FLOOR_LINE - SPRITE_FLOOR_BELOW * unit;

    div()
        .absolute()
        .bottom(px(div_bottom))
        .left(px(div_left))
        .w(px(div_w))
        .h(px(div_h))
        .child(img(hero_img).size_full().object_fit(gpui::ObjectFit::Fill))
        .into_any_element()
}

fn placement(offset: isize) -> (f32, f32, f32) {
    let sign = offset.signum() as f32;
    match offset.abs() {
        0 => (0.0, 1.0, 1.0),
        1 => (1.62 * sign, 0.58, 0.60),
        _ => (2.70 * sign, 0.48, 0.24),
    }
}

fn render_carousel(
    app: &LauncherApp,
    current_idx: usize,
    center_x: f32,
    unit: f32,
    cx: &mut Context<LauncherApp>,
) -> AnyElement {
    let locale = app.locale();
    let total = app.instances.len() as isize;
    let center = current_idx as isize;

    let mut layers: Vec<AnyElement> = Vec::new();
    for offset in [-2isize, 2, -1, 1, 0] {
        let idx = center + offset;
        let (slide, scale, dim) = placement(offset);
        let size = unit * scale;
        let sprite_w = SPRITE_UNITS_W * size;
        let sprite_h = SPRITE_UNITS_H * size;
        let sprite_left = center_x + slide * unit - sprite_w * 0.5;
        let sprite_bottom = FLOOR_LINE - SPRITE_FLOOR_BELOW * size;
        let hit_w = 1.5 * size;
        let hit_h = 1.532 * size;
        let hit_left = center_x + slide * unit - hit_w * 0.5;

        if idx == -1 || idx == total {
            layers.push(
                div()
                    .absolute()
                    .bottom(px(sprite_bottom))
                    .left(px(sprite_left))
                    .w(px(sprite_w))
                    .h(px(sprite_h))
                    .opacity(dim)
                    .child(
                        img(app.ghost_render.clone())
                            .size_full()
                            .object_fit(gpui::ObjectFit::Fill),
                    )
                    .into_any_element(),
            );
            layers.push(
                div()
                    .id(SharedString::from(format!("ghost-{offset}")))
                    .absolute()
                    .bottom(px(FLOOR_LINE))
                    .left(px(hit_left))
                    .w(px(hit_w))
                    .h(px(hit_h))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.creating_open = true;
                        cx.notify();
                    }))
                    .into_any_element(),
            );
            continue;
        }

        if idx < 0 || idx >= total {
            continue;
        }

        let inst = &app.instances[idx as usize];
        let inst_id = inst.id.clone();
        let inst_for_menu = inst.clone();
        let block = block_for(&inst.id, &inst.game_version, inst.block.as_deref());
        let task = app.task_of(&inst.id);
        let running = matches!(task, TaskState::Running { .. });
        let crashed = matches!(task, TaskState::Failed { .. });
        let dl_ratio = match task {
            TaskState::Downloading { done, total } if *total > 0 => {
                Some((*done as f32 / *total as f32).clamp(0.0, 1.0))
            }
            _ => None,
        };
        let caption = format!("MC {}", inst.game_version);
        let slot_img = app.stage_image_for(
            &inst.id,
            block,
            Some((&inst.name, &caption)),
            offset == 0,
        );

        layers.push(
            div()
                .absolute()
                .bottom(px(sprite_bottom))
                .left(px(sprite_left))
                .w(px(sprite_w))
                .h(px(sprite_h))
                .opacity(dim)
                .child(img(slot_img).size_full().object_fit(gpui::ObjectFit::Fill))
                .into_any_element(),
        );

        layers.push(
            div()
                .id(SharedString::from(format!("slot-{}", inst.id)))
                .group(SharedString::from(format!("grp-{}", inst.id)))
                .absolute()
                .bottom(px(FLOOR_LINE))
                .left(px(hit_left))
                .w(px(hit_w))
                .h(px(hit_h))
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        this.instance_menu = Some((inst_for_menu.clone(), event.position));
                        this.instance_menu_armed = false;
                        cx.notify();
                    }),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if offset == 0 {
                        this.toggle_drawer(cx);
                    } else {
                        this.select_instance(inst_id.clone(), cx);
                    }
                }))
                .when(offset != 0 && dl_ratio.is_some(), |el| {
                    el.child(
                        div()
                            .absolute()
                            .bottom(px(-8.0))
                            .left(px(hit_w * 0.18))
                            .w(px(hit_w * 0.64))
                            .h(px(2.0))
                            .rounded(theme::radius_pill())
                            .bg(theme::raised_hover())
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(gpui::relative(dl_ratio.unwrap_or(0.0)))
                                    .bg(theme::text()),
                            ),
                    )
                })
                .when(running || crashed, |el| {
                    el.child(
                        div()
                            .absolute()
                            .bottom(px(-36.0))
                            .left_0()
                            .right_0()
                            .flex()
                            .justify_center()
                            .child(
                                div()
                                    .px(px(10.0))
                                    .py(px(3.0))
                                    .rounded(theme::radius_pill())
                                    .bg(if running {
                                        theme::raised_hover()
                                    } else {
                                        theme::accent_tint()
                                    })
                                    .border_1()
                                    .border_color(if running {
                                        theme::edge_strong()
                                    } else {
                                        theme::accent_line()
                                    })
                                    .text_size(px(11.0))
                                    .text_color(if running {
                                        theme::text()
                                    } else {
                                        theme::danger()
                                    })
                                    .child(if running {
                                        tr(locale, "stage.running")
                                    } else {
                                        tr(locale, "stage.crashed")
                                    }),
                            ),
                    )
                })
                .when(offset == 0 && !running && !crashed, |el| {
                    el.child(
                        div()
                            .absolute()
                            .bottom(px(-30.0))
                            .left_0()
                            .right_0()
                            .flex()
                            .justify_center()
                            .text_size(px(13.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme::text())
                            .opacity(0.0)
                            .group_hover(
                                SharedString::from(format!("grp-{}", inst.id)),
                                |s| s.opacity(0.9),
                            )
                            .child(if app.drawer_open {
                                tr(locale, "common.close")
                            } else {
                                tr(locale, "stage.manage")
                            }),
                    )
                })
                .into_any_element(),
        );
    }

    div()
        .absolute()
        .inset_0()
        .children(layers)
        .into_any_element()
}

fn render_footer(
    app: &LauncherApp,
    selected: Option<&Instance>,
    locale: crate::ui::i18n::Locale,
    panel_w: f32,
    island_room: f32,
    cx: &mut Context<LauncherApp>,
) -> AnyElement {
    let Some(inst) = selected else {
        return div()
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .h(px(96.0))
            .pl(px(28.0))
            .pr(px(28.0 + panel_w))
            .flex()
            .items_center()
            .justify_between()
            .child(div().w(px(200.0)))
            .child(
                div()
                    .id("footer-new-empty")
                    .px(px(34.0))
                    .py(px(10.0))
                    .font_family(theme::FONT_DISPLAY)
                    .text_size(px(24.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme::text())
                    .cursor_pointer()
                    .hover(|s| s.opacity(0.85))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.creating_open = true;
                        cx.notify();
                    }))
                    .child(tr(locale, "stage.new")),
            )
            .child(
                div()
                    .w(px(200.0))
                    .flex()
                    .justify_end()
                    .child(
                        div()
                            .id("footer-install-pack")
                            .text_size(px(14.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme::muted())
                            .cursor_pointer()
                            .hover(|s| s.text_color(theme::text()))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.view = MainView::Discover;
                                this.discover.ensure_loaded(this.core.clone(), cx);
                                cx.notify();
                            }))
                            .child(tr(locale, "stage.installPack")),
                    ),
            )
            .into_any_element();
    };

    let task = app.task_of(&inst.id);

    div()
        .absolute()
        .bottom_0()
        .left_0()
        .right_0()
        .h(px(96.0))
        .pl(px(28.0))
        .pr(px(28.0 + panel_w))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(20.0))
        .child(div().w(px(220.0)).when(app.renaming_stage, |el| {
            el.child(app.stage_rename_input.clone())
        }))
        .child(render_island(app, inst, task, locale, island_room, cx))
        .child(div().w(px(220.0)))
        .into_any_element()
}

fn render_island(
    app: &LauncherApp,
    inst: &Instance,
    task: &TaskState,
    locale: crate::ui::i18n::Locale,
    room: f32,
    cx: &mut Context<LauncherApp>,
) -> AnyElement {
    match task {
        TaskState::Running { .. } => {
            let sample = app.live_sample.as_ref();
            let cpu = sample.map(|s| s.cpu.round().min(100.0) as u32).unwrap_or(0);
            let ram = sample
                .map(|s| format!("{} GB", format_bytes_gb(s.memory)))
                .unwrap_or_else(|| "0.0 GB".to_string());
            let disk = sample
                .map(|s| format_rate(s.disk_read + s.disk_write))
                .unwrap_or_else(|| "0 KB/s".to_string());
            let id_for_console = inst.id.clone();
            let width = room.clamp(260.0, 576.0);
            let show_mem = width >= 430.0;
            let show_disk = width >= 540.0;

            div()
                .flex()
                .items_center()
                .justify_between()
                .w(px(width))
                .h(px(62.0))
                .pl(px(14.0))
                .pr(px(10.0))
                .rounded(theme::radius_pill())
                .bg(rgba(0xffffff0f))
                .border_1()
                .border_color(rgba(0xffffff29))
                .child(skin_avatar(
                    app.skin_head.clone(),
                    app.active_account()
                        .map(|a| a.name.as_str())
                        .unwrap_or("P"),
                    px(32.0),
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(18.0))
                        .child(stat_cell("CPU", format!("{cpu}%"), cpu >= 85))
                        .when(show_mem, |el| el.child(stat_cell("RAM", ram, false)))
                        .when(show_disk, |el| el.child(stat_cell("DISK", disk, false))),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .id("island-console")
                                .flex()
                                .items_center()
                                .justify_center()
                                .w(px(42.0))
                                .h(px(42.0))
                                .rounded(theme::radius_pill())
                                .bg(theme::raised_hover())
                                .border_1()
                                .border_color(theme::edge())
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_console_for(id_for_console.clone(), cx);
                                }))
                                .child(svg_icon("icons/terminal.svg", px(18.0), theme::soft())),
                        )
                        .child(
                            div()
                                .id("island-end")
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .h(px(42.0))
                                .px(px(16.0))
                                .rounded(theme::radius_pill())
                                .bg(theme::raised_hover())
                                .border_1()
                                .border_color(theme::edge())
                                .text_size(px(14.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme::danger())
                                .cursor_pointer()
                                .hover(|s| s.bg(theme::accent_tint()).border_color(theme::accent_line()))
                                .on_click(cx.listener(|this, _, _, cx| this.cancel_selected(cx)))
                                .child(
                                    div()
                                        .w(px(10.0))
                                        .h(px(10.0))
                                        .rounded(px(3.0))
                                        .bg(theme::danger()),
                                )
                                .child(tr(locale, "stage.end")),
                        ),
                )
                .into_any_element()
        }
        TaskState::Preparing | TaskState::Downloading { .. } | TaskState::Starting => {
            let (label, pct, cancellable) = match task {
                TaskState::Preparing => (tr(locale, "task.preparing").to_string(), None, true),
                TaskState::Downloading { done, total } => {
                    let ratio = if *total > 0 {
                        Some((*done as f32 / *total as f32).clamp(0.0, 1.0))
                    } else {
                        None
                    };
                    let pct_text = ratio
                        .map(|r| {
                            format!(
                                "{} {}%",
                                tr(locale, "task.downloading"),
                                (r * 100.0).round() as u32
                            )
                        })
                        .unwrap_or_else(|| tr(locale, "task.downloading").to_string());
                    (pct_text, ratio, true)
                }
                TaskState::Starting => (tr(locale, "task.starting").to_string(), None, false),
                _ => (String::new(), None, false),
            };

            div()
                .flex()
                .items_center()
                .justify_between()
                .w(px(300.0))
                .h(px(54.0))
                .pl(px(14.0))
                .pr(px(9.0))
                .rounded(theme::radius_pill())
                .bg(rgba(0xffffff0f))
                .border_1()
                .border_color(theme::accent_line())
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(5.0))
                        .flex_1()
                        .mr(px(12.0))
                        .child(
                            div()
                                .text_size(px(13.5))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme::text())
                                .child(label),
                        )
                        .child(
                            div()
                                .w_full()
                                .h(px(3.0))
                                .rounded(theme::radius_pill())
                                .bg(theme::raised_hover())
                                .overflow_hidden()
                                .child(
                                    div()
                                        .h_full()
                                        .w(gpui::relative(pct.unwrap_or(0.35)))
                                        .bg(theme::accent())
                                        .rounded(theme::radius_pill()),
                                ),
                        ),
                )
                .when(cancellable, |el| {
                    el.child(
                        div()
                            .id("island-cancel")
                            .flex()
                            .items_center()
                            .justify_center()
                            .w(px(36.0))
                            .h(px(36.0))
                            .rounded(theme::radius_pill())
                            .bg(theme::raised_hover())
                            .border_1()
                            .border_color(theme::edge())
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| this.cancel_selected(cx)))
                            .child(svg_icon("icons/close.svg", px(14.0), theme::soft())),
                    )
                })
                .into_any_element()
        }
        TaskState::Idle | TaskState::Failed { .. } => {
            let disabled = app.signing_in || inst.installing;
            div()
                .id("island-play")
                .flex()
                .items_center()
                .justify_center()
                .w(px(176.0))
                .h(px(54.0))
                .rounded(theme::radius_pill())
                .bg(rgba(0xffffff0f))
                .border_1()
                .border_color(rgba(0xffffff29))
                .font_family(theme::FONT_DISPLAY)
                .text_size(px(20.0))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(if disabled {
                    theme::faint()
                } else {
                    theme::text()
                })
                .when(!disabled, |el| {
                    el.cursor_pointer()
                        .hover(|s| s.bg(rgba(0xffffff1a)).border_color(rgba(0xffffff47)))
                        .on_click(cx.listener(|this, _, _, cx| this.play_selected(cx)))
                })
                .child(tr(locale, "stage.play"))
                .into_any_element()
        }
    }
}

fn stat_cell(label: &'static str, value: String, hot: bool) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(eyebrow(label))
        .child(
            div()
                .font_family(theme::FONT_MONO)
                .text_size(px(13.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(if hot { theme::warning() } else { theme::text() })
                .child(value),
        )
}

pub fn render_instance_menu(app: &LauncherApp, cx: &mut Context<LauncherApp>) -> AnyElement {
    let Some((inst, pos)) = app.instance_menu.clone() else {
        return div().into_any_element();
    };
    let locale = app.locale();
    let busy = app.is_busy(&inst.id);
    let id_manage = inst.id.clone();
    let id_rename = inst.id.clone();
    let id_folder = inst.id.clone();
    let id_delete = inst.id.clone();
    let inst_dup = inst.clone();
    let left = pos.x.max(px(12.0)).min(px(940.0));
    let top = pos.y.max(px(60.0)).min(px(500.0));

    div()
        .id("inst-menu-backdrop")
        .absolute()
        .inset_0()
        .occlude()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.instance_menu = None;
                this.instance_menu_armed = false;
                cx.notify();
            }),
        )
        .child(
            div()
                .id("inst-menu-card")
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .absolute()
                .left(left)
                .top(top)
                .w(px(210.0))
                .p(px(6.0))
                .rounded(theme::radius_m())
                .bg(theme::panel_solid())
                .border_1()
                .border_color(theme::edge())
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(menu_item("im-manage", "Manage", false, cx.listener(move |this, _, _, cx| {
                    this.instance_menu = None;
                    this.select_instance(id_manage.clone(), cx);
                    this.drawer_open = true;
                    this.refresh_drawer_tab(cx);
                    cx.notify();
                })))
                .child(menu_item("im-rename", "Rename", false, cx.listener(move |this, _, window, cx| {
                    this.select_instance(id_rename.clone(), cx);
                    this.start_stage_rename(window, cx);
                })))
                .child(menu_item("im-dup", tr(locale, "instance.duplicate"), false, cx.listener(move |this, _, _, cx| {
                    this.instance_menu = None;
                    if !busy {
                        this.duplicating = Some(inst_dup.clone());
                        this.modals.dup_name.update(cx, |i, cx| {
                            i.set_value(format!("{} Copy", inst_dup.name), cx);
                        });
                    }
                    cx.notify();
                })))
                .child(menu_item("im-folder", tr(locale, "instance.folder"), false, cx.listener(move |this, _, _, cx| {
                    this.instance_menu = None;
                    if let Some(core) = &this.core {
                        let _ = core.open_instance_dir(&id_folder);
                    }
                    cx.notify();
                })))
                .child(div().h(px(1.0)).my(px(4.0)).bg(theme::edge()))
                .child(menu_item(
                    "im-delete",
                    if app.instance_menu_armed {
                        tr(locale, "instance.confirmDelete")
                    } else {
                        tr(locale, "instance.delete")
                    },
                    true,
                    cx.listener(move |this, _, _, cx| {
                        if busy {
                            return;
                        }
                        if !this.instance_menu_armed {
                            this.instance_menu_armed = true;
                            cx.notify();
                        } else {
                            this.instance_menu = None;
                            this.instance_menu_armed = false;
                            this.delete_instance(id_delete.clone(), cx);
                        }
                    }),
                )),
        )
        .into_any_element()
}

fn menu_item(
    id: &'static str,
    label: &'static str,
    danger: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .h(px(34.0))
        .px(px(10.0))
        .rounded(theme::radius_s())
        .text_size(px(13.0))
        .text_color(if danger { theme::danger() } else { theme::text() })
        .cursor_pointer()
        .hover(|s| s.bg(theme::raised_hover()))
        .on_click(on_click)
        .child(label)
}
