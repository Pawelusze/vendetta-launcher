use std::time::Instant;

use cobble_core::catalog::{SearchSort, Side};
use cobble_core::instances::{ContentKind, Instance};
use gpui::{
    AnyElement, AppContext, Context, Entity, Focusable, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, ParentElement, Render, StatefulInteractiveElement, Styled, Window,
    div, prelude::FluentBuilder, px,
};

use crate::anim;
use crate::features::instance::content_tab::ContentTabView;
use crate::features::instance::icon::instance_icon_el;
use crate::features::instance::look::LookTabView;
use crate::features::instance::menu::{InstanceMenuState, render_instance_menu};
use crate::features::instance::screenshots::ScreenshotsTabView;
use crate::features::instance::settings::InstanceSettingsView;
use crate::features::instance::worlds::WorldsTabView;
use crate::i18n::tr;
use crate::render::image_queue::ImageQueue;
use crate::render::surface::glass_panel;
use crate::state::store::AppStore;
use crate::theme;
use crate::ui::empty_state::{EmptyIcon, empty_state};
use crate::ui::icon::icon;
use crate::ui::label::title;
use crate::ui::segmented::{SegmentedOption, SegmentedStyle, SegmentedTrack, segmented};
use crate::ui::text_input::{TextInput, TextInputEvent};

const DRAWER_PANEL_ID: u64 = 2;
const FADE_IN_MS: f32 = 200.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawerTab {
    Mod,
    Resourcepack,
    Shader,
    Worlds,
    Screenshots,
    Look,
    Settings,
}

impl DrawerTab {
    fn content_kind(self) -> Option<ContentKind> {
        match self {
            Self::Mod => Some(ContentKind::Mod),
            Self::Resourcepack => Some(ContentKind::Resourcepack),
            Self::Shader => Some(ContentKind::Shader),
            _ => None,
        }
    }
}

pub struct InstanceDrawerView {
    pub instance_id: String,
    pub width: f32,
    tab: DrawerTab,
    tab_track: SegmentedTrack,
    sort: SearchSort,
    side: Option<Side>,
    renaming: bool,
    rename_input: Entity<TextInput>,
    menu: Option<InstanceMenuState>,
    content_tabs: [Option<Entity<ContentTabView>>; 3],
    worlds_tab: Option<Entity<WorldsTabView>>,
    shots_tab: Option<Entity<ScreenshotsTabView>>,
    look_tab: Option<Entity<LookTabView>>,
    settings_tab: Option<Entity<InstanceSettingsView>>,
    opened_at: Instant,
    images: ImageQueue,
}

impl InstanceDrawerView {
    pub fn new(instance: &Instance, width: f32, cx: &mut Context<Self>) -> Self {
        let store = AppStore::of(cx);
        let initial_tab = if instance.loader.is_some() {
            DrawerTab::Mod
        } else {
            DrawerTab::Resourcepack
        };
        let rename_input = cx.new(|cx| {
            let mut inp = TextInput::new("", cx);
            inp.max_len = Some(48);
            inp.font_family = theme::FONT_EDITORIAL;
            inp.font_size = 24.0;
            inp.bold = true;
            inp
        });
        cx.subscribe(&rename_input, |this, _, ev, cx| match ev {
            TextInputEvent::Submit | TextInputEvent::Blur => this.commit_rename(cx),
            TextInputEvent::Escape => {
                this.renaming = false;
                cx.notify();
            }
            TextInputEvent::Change => {}
        })
        .detach();

        cx.observe(&store.instances, |_, _, cx| cx.notify())
            .detach();
        cx.observe(&store.settings, |_, _, cx| cx.notify()).detach();

        let images = ImageQueue::new(4);
        images.ensure_icon(&instance.id, instance.icon.as_deref(), cx);

        Self {
            instance_id: instance.id.clone(),
            width,
            tab: initial_tab,
            tab_track: SegmentedTrack::new(),
            sort: SearchSort::Relevance,
            side: None,
            renaming: false,
            rename_input,
            menu: None,
            content_tabs: [None, None, None],
            worlds_tab: None,
            shots_tab: None,
            look_tab: None,
            settings_tab: None,
            opened_at: Instant::now(),
            images,
        }
    }

    pub fn close_overlays(&mut self, cx: &mut Context<Self>) -> bool {
        if self.menu.take().is_some() {
            cx.notify();
            return true;
        }
        if self.renaming {
            self.renaming = false;
            cx.notify();
            return true;
        }
        if let Some(ref ct) = self.active_content_tab()
            && ct.update(cx, |v, cx| v.close_overlays(cx))
        {
            return true;
        }
        if let Some(ref st) = self.settings_tab
            && st.update(cx, |v, cx| v.close_overlays(cx))
        {
            return true;
        }
        false
    }

    pub fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.renaming || self.menu.is_some() {
            return false;
        }
        // First delegate to the active tab view
        match self.tab {
            DrawerTab::Mod | DrawerTab::Resourcepack | DrawerTab::Shader => {
                if let Some(ref ct) = self.active_content_tab()
                    && ct.update(cx, |v, cx| v.handle_key_down(event, window, cx))
                {
                    return true;
                }
            }
            DrawerTab::Worlds => {
                if let Some(ref wt) = self.worlds_tab
                    && wt.update(cx, |v, cx| v.handle_key_down(event, window, cx))
                {
                    return true;
                }
            }
            DrawerTab::Look => {
                if let Some(ref lt) = self.look_tab
                    && lt.update(cx, |v, cx| v.handle_key_down(event, window, cx))
                {
                    return true;
                }
            }
            DrawerTab::Screenshots | DrawerTab::Settings => {}
        }

        // Left/Right switches drawer tabs when no text input is focused
        let ks = &event.keystroke;
        let text_focused = match self.tab {
            DrawerTab::Mod | DrawerTab::Resourcepack | DrawerTab::Shader => self
                .active_content_tab()
                .is_some_and(|ct| ct.read(cx).is_search_focused(window, cx)),
            DrawerTab::Look => self
                .look_tab
                .as_ref()
                .is_some_and(|lt| lt.read(cx).is_search_focused(window, cx)),
            DrawerTab::Settings => true,
            _ => false,
        };
        if !text_focused
            && !ks.modifiers.platform
            && !ks.modifiers.control
            && !ks.modifiers.alt
            && matches!(ks.key.as_str(), "left" | "right")
        {
            const ORDER: [DrawerTab; 7] = [
                DrawerTab::Mod,
                DrawerTab::Resourcepack,
                DrawerTab::Shader,
                DrawerTab::Worlds,
                DrawerTab::Screenshots,
                DrawerTab::Look,
                DrawerTab::Settings,
            ];
            let cur = ORDER.iter().position(|t| *t == self.tab).unwrap_or(0);
            let next = if ks.key == "right" {
                (cur + 1) % ORDER.len()
            } else {
                (cur + ORDER.len() - 1) % ORDER.len()
            };
            self.switch_tab(ORDER[next], cx);
            return true;
        }

        self.handle_typeahead(event, window, cx)
    }

    pub fn handle_typeahead(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.renaming || self.menu.is_some() {
            return false;
        }
        let ks = &event.keystroke;
        if ks.modifiers.platform || ks.modifiers.control || ks.modifiers.alt {
            return false;
        }
        let Some(ref ch) = ks.key_char else {
            return false;
        };
        if ch.chars().count() != 1 || ch == " " {
            return false;
        }
        let Some(ref ct) = self.active_content_tab() else {
            return false;
        };
        ct.update(cx, |v, cx| v.inject_typeahead(ch, window, cx))
    }

    fn current_instance(&self, cx: &Context<Self>) -> Option<Instance> {
        AppStore::of(cx)
            .instances
            .read(cx)
            .list
            .iter()
            .find(|i| i.id == self.instance_id)
            .cloned()
    }

    fn active_content_tab(&self) -> Option<Entity<ContentTabView>> {
        let idx = content_tab_index(self.tab.content_kind()?);
        self.content_tabs[idx].clone()
    }

    fn switch_tab(&mut self, next: DrawerTab, cx: &mut Context<Self>) {
        if self.tab == next {
            return;
        }
        if let Some(ref ct) = self.active_content_tab() {
            let r = ct.read(cx);
            self.sort = r.sort();
            self.side = r.side();
        }
        self.tab = next;
        cx.notify();
    }

    fn start_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(inst) = self.current_instance(cx) else {
            return;
        };
        self.renaming = true;
        self.rename_input
            .update(cx, |inp, cx| inp.set_value(inst.name, true, cx));
        self.rename_input.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    fn commit_rename(&mut self, cx: &mut Context<Self>) {
        if !self.renaming {
            return;
        }
        self.renaming = false;
        let Some(inst) = self.current_instance(cx) else {
            return;
        };
        let draft = self.rename_input.read(cx).value.trim().to_owned();
        if !draft.is_empty() && draft != inst.name {
            AppStore::of(cx)
                .instances
                .update(cx, |s, cx| s.rename(inst.id, draft, cx));
        }
        cx.notify();
    }
}

impl Render for InstanceDrawerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(instance) = self.current_instance(cx) else {
            return div().into_any_element();
        };
        let store = AppStore::of(cx);
        let lang = store.lang(cx);
        self.images
            .ensure_icon(&instance.id, instance.icon.as_deref(), cx);

        let opacity = if anim::reduced_motion() {
            1.0
        } else {
            let p = (self.opened_at.elapsed().as_secs_f32() * 1000.0 / FADE_IN_MS).clamp(0.0, 1.0);
            if p < 1.0 && window.is_window_active() {
                window.request_animation_frame();
            }
            anim::EASE_OUT.eval(p)
        };

        let inst_menu = instance.clone();
        let header = div()
            .w_full()
            .mb(px(12.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &gpui::MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.menu = Some(InstanceMenuState {
                        instance: inst_menu.clone(),
                        position: ev.position,
                        armed: false,
                    });
                    cx.notify();
                }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(14.0))
                    .child(instance_icon_el(
                        &instance.id,
                        instance.icon.as_deref(),
                        46.0,
                    ))
                    .child(if self.renaming {
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(self.rename_input.clone())
                            .into_any_element()
                    } else {
                        div()
                            .id("drawer-rename")
                            .flex_1()
                            .min_w_0()
                            .tooltip(crate::ui::tooltip::tooltip_text(tr(
                                lang,
                                "tooltip.renameHint",
                            )))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.start_rename(window, cx);
                            }))
                            .child(title(instance.name.clone()))
                            .into_any_element()
                    }),
            )
            .child(
                div()
                    .id("drawer-close")
                    .size(px(30.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(theme::r_pill())
                    .bg(theme::raised())
                    .border_1()
                    .border_color(theme::edge())
                    .text_color(theme::muted())
                    .hover(|s| s.bg(theme::raised_hover()).text_color(theme::text()))
                    .on_click(|_, _, cx| {
                        AppStore::of(cx).ui.update(cx, |u, cx| {
                            u.drawer = false;
                            cx.notify();
                        });
                    })
                    .child(icon("icons/close.svg", px(12.0))),
            );

        let this_tab = cx.entity().clone();
        let tab_opts = vec![
            SegmentedOption {
                value: DrawerTab::Mod,
                label: tr(lang, "drawer.mods").into(),
            },
            SegmentedOption {
                value: DrawerTab::Resourcepack,
                label: tr(lang, "drawer.textures").into(),
            },
            SegmentedOption {
                value: DrawerTab::Shader,
                label: tr(lang, "drawer.shaders").into(),
            },
            SegmentedOption {
                value: DrawerTab::Worlds,
                label: tr(lang, "drawer.worlds").into(),
            },
            SegmentedOption {
                value: DrawerTab::Screenshots,
                label: tr(lang, "drawer.screenshots").into(),
            },
            SegmentedOption {
                value: DrawerTab::Look,
                label: tr(lang, "drawer.look").into(),
            },
        ];

        let tabs_bar = div()
            .w_full()
            .flex_none()
            .pb(px(8.0))
            .mb(px(12.0))
            .border_b_1()
            .border_color(theme::edge())
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .child(div().flex_1().min_w_0().overflow_hidden().child(segmented(
                "drawer-tabs",
                self.tab_track.clone(),
                self.tab,
                tab_opts,
                SegmentedStyle {
                    small: false,
                    plain: true,
                    compact_tabs: true,
                },
                move |next, _, cx| {
                    this_tab.update(cx, |v, cx| v.switch_tab(next, cx));
                },
            )))
            .child(
                div()
                    .id("drawer-gear")
                    .size(px(30.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(theme::r_pill())
                    .bg(if self.tab == DrawerTab::Settings {
                        theme::raised()
                    } else {
                        gpui::transparent_black()
                    })
                    .when(self.tab == DrawerTab::Settings, |el| {
                        el.border_1().border_color(theme::edge())
                    })
                    .text_color(if self.tab == DrawerTab::Settings {
                        theme::text()
                    } else {
                        theme::muted()
                    })
                    .hover(|s| s.bg(theme::raised()).text_color(theme::text()))
                    .tooltip(crate::ui::tooltip::tooltip_text(tr(lang, "settings.title")))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.switch_tab(DrawerTab::Settings, cx);
                    }))
                    .child(icon("icons/gear.svg", px(18.0))),
            );

        let body: AnyElement = match self.tab {
            DrawerTab::Settings => {
                let ent = self
                    .settings_tab
                    .get_or_insert_with(|| {
                        let inst = instance.clone();
                        cx.new(|cx| InstanceSettingsView::new(&inst, cx))
                    })
                    .clone();
                scroll_body("drawer-body-settings", ent.into_any_element())
            }
            DrawerTab::Worlds => {
                let ent = self
                    .worlds_tab
                    .get_or_insert_with(|| {
                        let id = instance.id.clone();
                        cx.new(|cx| WorldsTabView::new(id, cx))
                    })
                    .clone();
                scroll_body("drawer-body-worlds", ent.into_any_element())
            }
            DrawerTab::Screenshots => {
                let ent = self
                    .shots_tab
                    .get_or_insert_with(|| {
                        let id = instance.id.clone();
                        cx.new(|cx| ScreenshotsTabView::new(id, cx))
                    })
                    .clone();
                scroll_body("drawer-body-shots", ent.into_any_element())
            }
            DrawerTab::Look => {
                let ent = self
                    .look_tab
                    .get_or_insert_with(|| {
                        let id = instance.id.clone();
                        cx.new(|cx| LookTabView::new(id, cx))
                    })
                    .clone();
                scroll_body("drawer-body-look", ent.into_any_element())
            }
            DrawerTab::Mod if instance.loader.is_none() => scroll_body(
                "drawer-body-modless",
                empty_state(
                    EmptyIcon::Package,
                    tr(lang, "content.needsLoader"),
                    tr(lang, "content.needsLoaderHint"),
                    false,
                    None,
                ),
            ),
            DrawerTab::Mod | DrawerTab::Resourcepack | DrawerTab::Shader => {
                let kind = self.tab.content_kind().unwrap();
                let idx = content_tab_index(kind);
                let ent = self.content_tabs[idx]
                    .get_or_insert_with(|| {
                        let id = instance.id.clone();
                        let sort = self.sort;
                        let side = self.side;
                        cx.new(|cx| ContentTabView::new(id, kind, sort, side, cx))
                    })
                    .clone();
                ent.into_any_element()
            }
        };

        let menu_el = self.menu.as_ref().map(|menu| {
            let this_ren = cx.entity().clone();
            let this_arm = cx.entity().clone();
            let this_close = cx.entity().clone();
            render_instance_menu(
                menu,
                false,
                window,
                move |window, cx| {
                    this_ren.update(cx, |v, cx| v.start_rename(window, cx));
                },
                move |_, cx| {
                    this_arm.update(cx, |v, cx| {
                        if let Some(ref mut m) = v.menu {
                            m.armed = true;
                            cx.notify();
                        }
                    });
                },
                move |_, cx| {
                    this_close.update(cx, |v, cx| {
                        v.menu = None;
                        cx.notify();
                    });
                },
                cx,
            )
        });

        let panel_inner = div()
            .id("instance-drawer")
            .w(px(self.width))
            .h_full()
            .pt(px(18.0))
            .pr(px(18.0))
            .pb(px(8.0))
            .pl(px(22.0))
            .flex()
            .flex_col()
            .rounded(theme::r_xl())
            .bg(gpui::rgba(0x0c0c0ee8))
            .border_1()
            .border_color(theme::edge())
            .overflow_hidden()
            .opacity(opacity)
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(header)
            .child(tabs_bar)
            .child(body);

        let wrapped = glass_panel(
            store.glass,
            DRAWER_PANEL_ID,
            26.0,
            0.13,
            false,
            panel_inner.into_any_element(),
        );

        div()
            .absolute()
            .top(px(4.0))
            .right(px(12.0))
            .bottom(px(12.0))
            .child(wrapped)
            .children(menu_el)
            .into_any_element()
    }
}

fn content_tab_index(kind: ContentKind) -> usize {
    match kind {
        ContentKind::Mod => 0,
        ContentKind::Resourcepack => 1,
        ContentKind::Shader => 2,
    }
}

fn scroll_body(id: &'static str, child: AnyElement) -> AnyElement {
    div()
        .id(id)
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .pr(px(4.0))
        .child(child)
        .into_any_element()
}
