use gpui::{
    AnyElement, App, ClickEvent, Entity, InteractiveElement, IntoElement, MouseButton,
    ParentElement, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::features::accounts::profile_menu::ProfileMenuView;
use crate::features::shell::window_controls::{drag_area, leading_padding, window_controls};
use crate::i18n::tr;
use crate::state::store::AppStore;
use crate::state::ui::View;
use crate::theme;
use crate::ui::icon::icon;
use crate::ui::segmented::{SegmentedOption, SegmentedStyle, SegmentedTrack, segmented};
use crate::ui::tooltip::tooltip_text;

pub fn render_navbar(
    profile_menu: Entity<ProfileMenuView>,
    nav_track: SegmentedTrack,
    window: &Window,
    cx: &App,
) -> AnyElement {
    let store = AppStore::of(cx);
    let lang = store.lang(cx);
    let view = store.ui.read(cx).view;

    let nav_seg = segmented(
        "nav-view",
        nav_track,
        view,
        vec![
            SegmentedOption {
                value: View::Home,
                label: tr(lang, "nav.start").into(),
            },
            SegmentedOption {
                value: View::Discover,
                label: tr(lang, "nav.modpacks").into(),
            },
        ],
        SegmentedStyle::default(),
        move |next, _, cx| {
            AppStore::of(cx).ui.update(cx, |ui, cx| {
                ui.set_view(next);
                cx.notify();
            });
        },
    );

    let new_btn = nav_icon_button(
        "nav-new-instance",
        "icons/plus.svg",
        tr(lang, "tooltip.newInstance"),
        false,
        move |_, _, cx| {
            AppStore::of(cx).ui.update(cx, |ui, cx| {
                ui.open_creating();
                cx.notify();
            });
        },
    );

    let selected_id = store.instances.read(cx).selected().map(|i| i.id.clone());
    let console_tip = if selected_id.is_some() {
        tr(lang, "tooltip.console")
    } else {
        tr(lang, "tooltip.consoleDisabled")
    };
    let console_btn = nav_icon_button(
        "nav-console",
        "icons/nav-console.svg",
        console_tip,
        selected_id.is_none(),
        move |_, _, cx| {
            if let Some(ref id) = selected_id {
                AppStore::of(cx).open_console(id.clone(), cx);
            }
        },
    );

    let settings_btn = nav_icon_button(
        "nav-settings",
        "icons/nav-settings.svg",
        tr(lang, "tooltip.settings"),
        false,
        move |_, _, cx| {
            AppStore::of(cx).ui.update(cx, |ui, cx| {
                ui.settings_open = !ui.settings_open;
                if ui.settings_open {
                    ui.drawer = false;
                    ui.creating = false;
                    ui.profiles_open = false;
                }
                cx.notify();
            });
        },
    )
    .mr(px(4.0));

    div()
        .id("navbar")
        .relative()
        .h(px(theme::NAVBAR_HEIGHT))
        .w_full()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(22.0))
        .pl(px(leading_padding()))
        .pr(px(22.0))
        .on_mouse_down(MouseButton::Left, |event, window, cx| {
            AppStore::of(cx).ui.update(cx, |u, cx| {
                let changed = u.drawer || u.settings_open || u.profiles_open;
                if changed {
                    u.drawer = false;
                    u.settings_open = false;
                    u.profiles_open = false;
                    cx.notify();
                }
            });
            if event.click_count == 2 {
                window.titlebar_double_click();
            } else if event.click_count == 1 {
                window.start_window_move();
            }
        })
        .child(
            div()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(nav_seg),
        )
        .child(drag_area().flex_1().h_full())
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(new_btn)
                .child(console_btn)
                .child(settings_btn)
                .child(profile_menu),
        )
        .children(window_controls(window))
        .into_any_element()
}

fn nav_icon_button(
    id: &'static str,
    icon_path: &'static str,
    tip: &'static str,
    disabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> gpui::Stateful<gpui::Div> {
    let mut el = div()
        .id(id)
        .size(px(36.0))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(theme::r_pill())
        .border_1()
        .border_color(gpui::transparent_black())
        .text_color(if disabled {
            theme::faint()
        } else {
            theme::soft()
        })
        .tooltip(tooltip_text(tip))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(icon(icon_path, px(19.0)));

    if !disabled {
        el = el
            .hover(|s| {
                s.bg(theme::raised())
                    .border_color(theme::edge())
                    .text_color(theme::text())
            })
            .on_click(on_click);
    }
    el
}
