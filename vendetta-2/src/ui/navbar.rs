use crate::app::{LauncherApp, MainView};
use crate::ui::i18n::tr;
use crate::ui::theme;
use crate::ui::widgets::{
    avatar_badge, eyebrow, primary_pill, segmented_bar, segmented_btn, skin_avatar, svg_icon,
};
use gpui::{
    AnyElement, Context, Focusable, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, StyledImage,
    WindowControlArea, div, img, prelude::FluentBuilder, px, rgba,
};

pub fn render_navbar(app: &LauncherApp, cx: &mut Context<LauncherApp>) -> AnyElement {
    let locale = app.locale();
    let has_selected = app.selected().is_some();

    div()
        .h(px(56.0))
        .w_full()
        .flex()
        .items_center()
        .pl(px(92.0))
        .pr(px(22.0))
        .gap(px(22.0))
        .child(
            segmented_bar()
                .child(segmented_btn(
                    "nav-home",
                    tr(locale, "nav.start"),
                    app.view == MainView::Home,
                    cx.listener(|this, _, _, cx| {
                        this.view = MainView::Home;
                        cx.notify();
                    }),
                ))
                .child(segmented_btn(
                    "nav-discover",
                    tr(locale, "nav.modpacks"),
                    app.view == MainView::Discover,
                    cx.listener(|this, _, _, cx| {
                        this.view = MainView::Discover;
                        this.drawer_open = false;
                        this.discover.ensure_loaded(this.core.clone(), cx);
                        cx.notify();
                    }),
                )),
        )
        .child(
            div()
                .flex_1()
                .h_full()
                .window_control_area(WindowControlArea::Drag),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(nav_icon_btn(
                    "nav-update",
                    "icons/update.svg",
                    false,
                    cx.listener(|this, _, _, cx| {
                        this.set_notice(format!("Vendetta {} is up to date", this.app_version), cx);
                    }),
                ))
                .child(nav_icon_btn(
                    "nav-console",
                    "icons/console.svg",
                    !has_selected,
                    cx.listener(|this, _, _, cx| {
                        if let Some(id) = this.selected_id.clone() {
                            this.open_console_for(id, cx);
                        }
                    }),
                ))
                .child(nav_icon_btn(
                    "nav-settings",
                    "icons/settings.svg",
                    false,
                    cx.listener(|this, _, _, cx| {
                        this.settings_open = !this.settings_open;
                        if this.settings_open {
                            this.drawer_open = false;
                            this.profiles_open = false;
                            let settings = this.settings.clone();
                            this.modals.sync_from_settings(&settings, cx);
                        }
                        cx.notify();
                    }),
                ))
                .child(div().ml(px(4.0)).child(render_profile_trigger(app, cx))),
        )
        .into_any_element()
}

fn nav_icon_btn(
    id: &'static str,
    icon_path: &'static str,
    disabled: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> gpui::Stateful<gpui::Div> {
    let color = if disabled { theme::faint() } else { theme::soft() };
    let mut el = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .w(px(36.0))
        .h(px(36.0))
        .rounded(theme::radius_pill())
        .child(svg_icon(icon_path, px(20.0), color));

    if !disabled {
        el = el
            .cursor_pointer()
            .hover(|s| s.bg(theme::raised()).border_1().border_color(theme::edge()))
            .on_click(on_click);
    }
    el
}

fn render_profile_trigger(app: &LauncherApp, cx: &mut Context<LauncherApp>) -> AnyElement {
    let locale = app.locale();
    if app.signing_in {
        return div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .h(px(36.0))
            .px(px(14.0))
            .rounded(theme::radius_pill())
            .bg(theme::raised())
            .border_1()
            .border_color(theme::accent_line())
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(theme::text())
                    .child(tr(locale, "profile.finish")),
            )
            .child(
                div()
                    .id("cancel-sign-in")
                    .text_size(px(12.0))
                    .text_color(theme::danger())
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| this.cancel_sign_in(cx)))
                    .child(tr(locale, "common.cancel")),
            )
            .into_any_element();
    }

    let active = app.active_account();
    div()
        .id("profile-trigger")
        .flex()
        .items_center()
        .gap(px(8.0))
        .h(px(38.0))
        .pl(px(6.0))
        .pr(px(10.0))
        .rounded(theme::radius_pill())
        .bg(if app.profiles_open {
            theme::raised_hover()
        } else {
            rgba(0x00000000).into()
        })
        .border_1()
        .border_color(if app.profiles_open {
            theme::edge_strong()
        } else {
            rgba(0x00000000).into()
        })
        .cursor_pointer()
        .hover(|s| s.bg(theme::raised()).border_color(theme::edge()))
        .on_click(cx.listener(|this, _, _, cx| this.toggle_profiles(cx)))
        .child(if let Some(account) = active {
            skin_avatar(app.skin_head.clone(), &account.name, px(24.0))
        } else {
            div()
                .flex()
                .items_center()
                .justify_center()
                .w(px(24.0))
                .h(px(24.0))
                .rounded(theme::radius_pill())
                .bg(theme::raised())
                .child(svg_icon("icons/plus.svg", px(14.0), theme::soft()))
                .into_any_element()
        })
        .child(
            div()
                .text_size(px(13.5))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(theme::text())
                .child(
                    active
                        .map(|a| SharedString::from(a.name.clone()))
                        .unwrap_or_else(|| SharedString::from(tr(locale, "profile.add"))),
                ),
        )
        .child(svg_icon("icons/chevron-down.svg", px(12.0), theme::muted()))
        .into_any_element()
}

pub fn render_profile_popover(app: &LauncherApp, cx: &mut Context<LauncherApp>) -> AnyElement {
    let locale = app.locale();
    let active = app.active_account().cloned();
    let others: Vec<_> = app
        .accounts
        .entries
        .iter()
        .filter(|a| Some(a.id.as_str()) != active.as_ref().map(|x| x.id.as_str()))
        .cloned()
        .collect();
    let search_q = app.profile_search_input.read(cx).value().trim().to_ascii_lowercase();
    let show_search = others.len() >= 6;
    let shown_others: Vec<_> = others
        .iter()
        .filter(|a| search_q.is_empty() || a.name.to_ascii_lowercase().contains(&search_q))
        .cloned()
        .collect();
    let demo_valid = {
        let v = app.profile_demo_input.read(cx).value();
        (3..=16).contains(&v.len()) && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };

    div()
        .id("profile-backdrop")
        .absolute()
        .inset_0()
        .occlude()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.profiles_open = false;
                this.profile_remove_armed = false;
                cx.notify();
            }),
        )
        .child(
            div()
                .id("profile-card")
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .absolute()
                .top(px(58.0))
                .right(px(20.0))
                .w(px(336.0))
                .p(px(16.0))
                .rounded(theme::radius_l())
                .bg(theme::panel_solid())
                .border_1()
                .border_color(theme::edge())
                .flex()
                .flex_col()
                .gap(px(16.0))
                .when_some(active, |el, acc| {
                    let acc_id = acc.id.clone();
                    let kind = if acc.demo { "Cracked" } else { "Microsoft" };
                    let bust = app.skin_bust.clone();
                    el.child(
                        div()
                            .relative()
                            .h(px(200.0))
                            .w_full()
                            .rounded(theme::radius_l())
                            .bg(theme::raised())
                            .border_1()
                            .border_color(theme::edge())
                            .overflow_hidden()
                            .flex()
                            .items_center()
                            .justify_center()
                            .when_some(bust, |hero, image| {
                                hero.child(
                                    div()
                                        .w(px(176.0))
                                        .h(px(176.0))
                                        .child(img(image).size_full().object_fit(gpui::ObjectFit::Contain)),
                                )
                            })
                            .child(
                                div()
                                    .absolute()
                                    .bottom(px(12.0))
                                    .left(px(14.0))
                                    .right(px(14.0))
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.0))
                                            .child(
                                                div()
                                                    .font_family(theme::FONT_DISPLAY)
                                                    .text_size(px(15.0))
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(theme::text())
                                                    .child(acc.name),
                                            )
                                            .child(eyebrow(kind)),
                                    )
                                    .child(
                                        div()
                                            .id("sign-out-btn")
                                            .px(px(10.0))
                                            .py(px(6.0))
                                            .rounded(theme::radius_pill())
                                            .bg(theme::well())
                                            .border_1()
                                            .border_color(if app.profile_remove_armed {
                                                theme::danger()
                                            } else {
                                                theme::edge()
                                            })
                                            .text_size(px(12.0))
                                            .text_color(if app.profile_remove_armed {
                                                theme::danger()
                                            } else {
                                                theme::muted()
                                            })
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                if !this.profile_remove_armed {
                                                    this.profile_remove_armed = true;
                                                    cx.notify();
                                                } else {
                                                    this.sign_out_account(acc_id.clone(), cx);
                                                }
                                            }))
                                            .child(if app.profile_remove_armed {
                                                tr(locale, "profile.confirmDelete")
                                            } else {
                                                tr(locale, "profile.signOut")
                                            }),
                                    ),
                            ),
                    )
                })
                .when(!others.is_empty(), |el| {
                    el.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(eyebrow(tr(locale, "profile.others")))
                            .when(show_search, |s| s.child(app.profile_search_input.clone()))
                            .children(shown_others.into_iter().map(|acc| {
                                let id = acc.id.clone();
                                let acc_menu = acc.clone();
                                let kind = if acc.demo { "Cracked" } else { "Microsoft" };
                                div()
                                    .id(SharedString::from(format!("acct-{}", acc.id)))
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .p(px(8.0))
                                    .rounded(theme::radius_s())
                                    .cursor_pointer()
                                    .hover(|s| s.bg(theme::raised()))
                                    .on_mouse_down(
                                        MouseButton::Right,
                                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                            this.profiles_open = false;
                                            this.account_menu =
                                                Some((acc_menu.clone(), event.position));
                                            this.account_menu_armed = false;
                                            this.account_renaming = false;
                                            cx.notify();
                                        }),
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.select_account(id.clone(), cx);
                                    }))
                                    .child(avatar_badge(&acc.name, px(26.0)))
                                    .child(
                                        div()
                                            .flex_1()
                                            .text_size(px(13.5))
                                            .text_color(theme::text())
                                            .child(acc.name),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(theme::muted())
                                            .child(kind),
                                    )
                            })),
                    )
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(eyebrow(tr(locale, "profile.addTitle")))
                        .child(
                            div()
                                .flex()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .id("add-ms-btn")
                                        .flex_1()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .gap(px(8.0))
                                        .h(px(38.0))
                                        .rounded(theme::radius_s())
                                        .bg(theme::raised())
                                        .border_1()
                                        .border_color(theme::edge_strong())
                                        .text_size(px(13.0))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(theme::text())
                                        .cursor_pointer()
                                        .hover(|s| s.bg(theme::raised_hover()))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.sign_in_microsoft(cx);
                                        }))
                                        .child("Microsoft"),
                                )
                                .when_some(app.prism_name.clone(), |el, prism| {
                                    el.child(
                                        div()
                                            .id("add-prism-btn")
                                            .flex_1()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .h(px(38.0))
                                            .px(px(8.0))
                                            .rounded(theme::radius_s())
                                            .bg(theme::raised())
                                            .border_1()
                                            .border_color(theme::edge_strong())
                                            .text_size(px(12.5))
                                            .text_color(theme::soft())
                                            .cursor_pointer()
                                            .hover(|s| s.bg(theme::raised_hover()))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.import_prism_account(cx);
                                            }))
                                            .child(format!("Prism: {prism}")),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(div().flex_1().child(app.profile_demo_input.clone()))
                                .child(
                                    primary_pill("add-demo-btn", tr(locale, "common.add"), !demo_valid)
                                        .when(demo_valid, |btn| {
                                            btn.on_click(cx.listener(|this, _, _, cx| {
                                                let name = this.profile_demo_input.read(cx).value().to_string();
                                                this.add_demo_account(name, cx);
                                            }))
                                        }),
                                ),
                        ),
                ),
        )
        .into_any_element()
}

pub fn render_account_menu(app: &LauncherApp, cx: &mut Context<LauncherApp>) -> AnyElement {
    let Some((acc, pos)) = app.account_menu.clone() else {
        return div().into_any_element();
    };
    let locale = app.locale();
    let left = pos.x.max(px(12.0)).min(px(940.0));
    let top = pos.y.max(px(60.0)).min(px(540.0));
    let acc_id_del = acc.id.clone();
    let acc_name_init = acc.name.clone();

    div()
        .id("acct-menu-backdrop")
        .absolute()
        .inset_0()
        .occlude()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.account_menu = None;
                this.account_menu_armed = false;
                this.account_renaming = false;
                cx.notify();
            }),
        )
        .child(
            div()
                .id("acct-menu-card")
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .absolute()
                .left(left)
                .top(top)
                .w(px(220.0))
                .p(px(8.0))
                .rounded(theme::radius_m())
                .bg(theme::panel_solid())
                .border_1()
                .border_color(theme::edge())
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .px(px(8.0))
                        .py(px(4.0))
                        .text_size(px(12.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme::muted())
                        .child(acc.name),
                )
                .when(acc.demo, |el| {
                    el.child(if app.account_renaming {
                        app.account_rename_input.clone().into_any_element()
                    } else {
                        div()
                            .id("am-rename")
                            .flex()
                            .items_center()
                            .h(px(32.0))
                            .px(px(8.0))
                            .rounded(theme::radius_s())
                            .text_size(px(13.0))
                            .text_color(theme::text())
                            .cursor_pointer()
                            .hover(|s| s.bg(theme::raised_hover()))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.account_renaming = true;
                                this.account_rename_input.update(cx, |i, cx| {
                                    i.set_value(acc_name_init.clone(), cx);
                                });
                                let fh = this.account_rename_input.read(cx).focus_handle(cx);
                                window.focus(&fh);
                                cx.notify();
                            }))
                            .child("Rename")
                            .into_any_element()
                    })
                })
                .child(
                    div()
                        .id("am-delete")
                        .flex()
                        .items_center()
                        .h(px(32.0))
                        .px(px(8.0))
                        .rounded(theme::radius_s())
                        .text_size(px(13.0))
                        .text_color(theme::danger())
                        .cursor_pointer()
                        .hover(|s| s.bg(theme::raised_hover()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.account_menu_armed {
                                this.account_menu_armed = true;
                                cx.notify();
                            } else {
                                this.account_menu = None;
                                this.account_menu_armed = false;
                                this.sign_out_account(acc_id_del.clone(), cx);
                            }
                        }))
                        .child(if app.account_menu_armed {
                            tr(locale, "profile.confirmDelete")
                        } else {
                            tr(locale, "profile.signOut")
                        }),
                ),
        )
        .into_any_element()
}
