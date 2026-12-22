use crate::app::{DropdownTarget, LauncherApp, OpenDropdown};
use crate::ui::art::BACKGROUNDS;
use crate::ui::blocks::{BLOCK_CATALOG, automatic_block, block_for};
use crate::ui::i18n::{compact_number, format_gb, tr};
use crate::ui::theme;
use crate::ui::widgets::{
    TextInput, TextInputEvent, avatar_badge, circle_button, empty_state, eyebrow, group_card,
    group_row, group_row_stacked, outline_pill, primary_pill, segmented_bar, segmented_btn,
    skeleton_box, skeleton_row, svg_icon,
};
use gpui::{
    AnyElement, AppContext, Context, Entity, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, ParentElement, SharedString, StatefulInteractiveElement, Styled, StyledImage,
    UniformListScrollHandle, Window, div, img, prelude::FluentBuilder, px, rgba, uniform_list,
};
use std::collections::HashSet;
use std::sync::Arc;
use vendetta::core::{
    ContentKind, Core, Hooks, Instance, Loader, LoaderKind, LwjglVersions, Screenshot, SearchHit,
    SearchQuery, Side, Update, World,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawerTab {
    Mods,
    Textures,
    Shaders,
    Worlds,
    Screenshots,
    Look,
    Settings,
}

impl DrawerTab {
    pub fn content_kind(self) -> Option<ContentKind> {
        match self {
            Self::Mods => Some(ContentKind::Mod),
            Self::Textures => Some(ContentKind::Resourcepack),
            Self::Shaders => Some(ContentKind::Shader),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LookSubTab {
    Art,
    Block,
}

pub struct DrawerState {
    pub tab: DrawerTab,
    pub look_sub: LookSubTab,
    pub search_input: Entity<TextInput>,
    pub name_input: Entity<TextInput>,
    pub pre_launch_input: Entity<TextInput>,
    pub post_exit_input: Entity<TextInput>,
    pub wrapper_input: Entity<TextInput>,
    pub notes_input: Entity<TextInput>,
    pub block_search_input: Entity<TextInput>,
    pub browse_hits: Vec<SearchHit>,
    pub browse_loading: bool,
    pub browse_gen: u64,
    pub browse_side: Option<Side>,
    pub browse_scroll: UniformListScrollHandle,
    pub updates: Vec<Update>,
    pub worlds: Vec<World>,
    pub worlds_loading: bool,
    pub screenshots: Vec<Screenshot>,
    pub screenshots_loading: bool,
    pub trash_armed: Option<String>,
    pub delete_armed: bool,
    pub target_game: String,
    pub target_loader: Option<LoaderKind>,
    pub target_loader_ver: String,
    pub target_lwjgl: Option<String>,
    pub loader_versions: Vec<String>,
    pub lwjgl_info: Option<LwjglVersions>,
    pub versions_loading: bool,
    pub custom_memory: bool,
    pub memory_mb: u32,
}

impl DrawerState {
    pub fn new(cx: &mut Context<LauncherApp>) -> Self {
        let search_input = cx.new(|cx| TextInput::new("Search Modrinth or installed...", cx).pill());
        cx.subscribe(&search_input, |this, _, event, cx| {
            if let TextInputEvent::Change | TextInputEvent::Submit(_) = event {
                this.refresh_drawer_tab(cx);
            }
        })
        .detach();

        let name_input = cx.new(|cx| TextInput::new("Instance name", cx).with_max_len(48));
        cx.subscribe(&name_input, |this, _, event, cx| {
            if let TextInputEvent::Submit(val) = event
                && let Some(id) = this.selected_id.clone()
            {
                this.rename_instance(id, val.clone(), cx);
            }
        })
        .detach();

        let pre_launch_input = cx.new(|cx| TextInput::new("Optional command", cx).with_max_len(256));
        let post_exit_input = cx.new(|cx| TextInput::new("Optional command", cx).with_max_len(256));
        let wrapper_input = cx.new(|cx| TextInput::new("Optional command", cx).with_max_len(256));
        let notes_input = cx.new(|cx| TextInput::new("Instance notes...", cx).with_max_len(2000));
        let block_search_input = cx.new(|cx| TextInput::new("Filter blocks...", cx).pill());
        cx.subscribe(&block_search_input, |_, _, event, cx| {
            if let TextInputEvent::Change = event {
                cx.notify();
            }
        })
        .detach();

        Self {
            tab: DrawerTab::Mods,
            look_sub: LookSubTab::Art,
            search_input,
            name_input,
            pre_launch_input,
            post_exit_input,
            wrapper_input,
            notes_input,
            block_search_input,
            browse_hits: Vec::new(),
            browse_loading: false,
            browse_gen: 0,
            browse_side: None,
            browse_scroll: UniformListScrollHandle::new(),
            updates: Vec::new(),
            worlds: Vec::new(),
            worlds_loading: false,
            screenshots: Vec::new(),
            screenshots_loading: false,
            trash_armed: None,
            delete_armed: false,
            target_game: String::new(),
            target_loader: None,
            target_loader_ver: String::new(),
            target_lwjgl: None,
            loader_versions: Vec::new(),
            lwjgl_info: None,
            versions_loading: false,
            custom_memory: false,
            memory_mb: 4096,
        }
    }

    pub fn reset_for_instance(
        &mut self,
        _id: &str,
        instance: Option<&Instance>,
        cx: &mut Context<LauncherApp>,
    ) {
        self.trash_armed = None;
        self.delete_armed = false;
        self.updates.clear();
        if let Some(inst) = instance {
            if inst.loader.is_none() && self.tab == DrawerTab::Mods {
                self.tab = DrawerTab::Textures;
            }
            self.name_input
                .update(cx, |i, cx| i.set_value(inst.name.clone(), cx));
            self.pre_launch_input
                .update(cx, |i, cx| i.set_value(inst.hooks.pre_launch.clone(), cx));
            self.post_exit_input
                .update(cx, |i, cx| i.set_value(inst.hooks.post_exit.clone(), cx));
            self.wrapper_input
                .update(cx, |i, cx| i.set_value(inst.hooks.wrapper.clone(), cx));
            self.notes_input
                .update(cx, |i, cx| i.set_value(inst.notes.clone(), cx));
            self.target_game = inst.game_version.clone();
            self.target_loader = inst.loader.as_ref().map(|l| l.kind);
            self.target_loader_ver = inst
                .loader
                .as_ref()
                .map(|l| l.version.clone())
                .unwrap_or_default();
            self.target_lwjgl = inst.lwjgl.clone();
            self.custom_memory = inst.memory_override.is_some();
            self.memory_mb = inst.memory_override.unwrap_or(4096);
        }
    }

    pub fn load_active_tab(
        &mut self,
        core: Option<Arc<Core>>,
        inst: Instance,
        cx: &mut Context<LauncherApp>,
    ) {
        let Some(core) = core else {
            return;
        };
        match self.tab {
            DrawerTab::Mods | DrawerTab::Textures | DrawerTab::Shaders => {
                let Some(kind) = self.tab.content_kind() else {
                    return;
                };
                if kind == ContentKind::Mod && inst.loader.is_none() {
                    self.browse_hits.clear();
                    self.browse_loading = false;
                    return;
                }
                self.browse_gen += 1;
                let ticket = self.browse_gen;
                self.browse_loading = true;
                let text = self.search_input.read(cx).value().trim().to_string();
                let kind_str = match kind {
                    ContentKind::Mod => "mod",
                    ContentKind::Resourcepack => "resourcepack",
                    ContentKind::Shader => "shader",
                };
                let query = SearchQuery {
                    text,
                    kind: kind_str.to_string(),
                    game_version: Some(inst.game_version.clone()),
                    loader: inst.loader.as_ref().map(|l| l.kind),
                    sort: "relevance".to_string(),
                    offset: 0,
                    category: None,
                    side: if kind == ContentKind::Mod {
                        self.browse_side
                    } else {
                        None
                    },
                };
                let inst_id = inst.id.clone();
                cx.notify();

                cx.spawn(async move |this, cx| {
                    let res = core
                        .spawn({
                            let c = Arc::clone(&core);
                            async move { c.search_projects(&query).await }
                        })
                        .await;
                    let updates = core
                        .spawn({
                            let c = Arc::clone(&core);
                            async move { c.content_updates(&inst_id).await.unwrap_or_default() }
                        })
                        .await
                        .unwrap_or_default();

                    let _ = this.update(cx, |app, cx| {
                        if app.drawer.browse_gen != ticket {
                            return;
                        }
                        app.drawer.browse_loading = false;
                        if let Ok(Ok(page)) = res {
                            app.drawer.browse_hits = page.hits;
                        }
                        app.drawer.updates = updates;
                        cx.notify();
                    });
                })
                .detach();
            }
            DrawerTab::Worlds => {
                self.worlds_loading = true;
                let id = inst.id.clone();
                cx.notify();
                cx.spawn(async move |this, cx| {
                    let worlds = core
                        .spawn({
                            let c = Arc::clone(&core);
                            async move { c.instance_worlds(id).await.unwrap_or_default() }
                        })
                        .await
                        .unwrap_or_default();
                    let _ = this.update(cx, |app, cx| {
                        app.drawer.worlds = worlds;
                        app.drawer.worlds_loading = false;
                        cx.notify();
                    });
                })
                .detach();
            }
            DrawerTab::Screenshots => {
                self.screenshots_loading = true;
                let id = inst.id.clone();
                cx.notify();
                cx.spawn(async move |this, cx| {
                    let shots = core
                        .spawn({
                            let c = Arc::clone(&core);
                            async move { c.instance_screenshots(id).await.unwrap_or_default() }
                        })
                        .await
                        .unwrap_or_default();
                    let _ = this.update(cx, |app, cx| {
                        app.drawer.screenshots = shots;
                        app.drawer.screenshots_loading = false;
                        cx.notify();
                    });
                })
                .detach();
            }
            DrawerTab::Settings => {
                self.load_version_options(core, cx);
            }
            DrawerTab::Look => {}
        }
    }

    pub fn load_version_options(&mut self, core: Arc<Core>, cx: &mut Context<LauncherApp>) {
        self.versions_loading = true;
        let game = self.target_game.clone();
        let loader = self.target_loader;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let loaders = if let Some(kind) = loader {
                core.spawn({
                    let c = Arc::clone(&core);
                    let g = game.clone();
                    async move { c.loader_versions(kind, &g).await.unwrap_or_default() }
                })
                .await
                .unwrap_or_default()
            } else {
                Vec::new()
            };
            let lwjgl = core
                .spawn({
                    let c = Arc::clone(&core);
                    let g = game.clone();
                    async move { c.lwjgl_versions(&g).await.ok() }
                })
                .await
                .ok()
                .flatten();

            let _ = this.update(cx, |app, cx| {
                app.drawer.versions_loading = false;
                if !loaders.is_empty() && !loaders.contains(&app.drawer.target_loader_ver) {
                    app.drawer.target_loader_ver = loaders[0].clone();
                }
                app.drawer.loader_versions = loaders;
                app.drawer.lwjgl_info = lwjgl;
                cx.notify();
            });
        })
        .detach();
    }
}

pub fn render_drawer(
    app: &LauncherApp,
    _window: &mut Window,
    cx: &mut Context<LauncherApp>,
) -> AnyElement {
    let Some(inst) = app.selected().cloned() else {
        return div().into_any_element();
    };
    let locale = app.locale();
    let tabs = [
        (DrawerTab::Mods, tr(locale, "drawer.mods")),
        (DrawerTab::Textures, tr(locale, "drawer.textures")),
        (DrawerTab::Shaders, tr(locale, "drawer.shaders")),
        (DrawerTab::Worlds, tr(locale, "drawer.worlds")),
        (DrawerTab::Screenshots, tr(locale, "drawer.screenshots")),
        (DrawerTab::Look, tr(locale, "drawer.look")),
        (DrawerTab::Settings, tr(locale, "drawer.settings")),
    ];

    div()
        .id("drawer-shell")
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .absolute()
        .top(px(60.0))
        .right(px(12.0))
        .bottom(px(12.0))
        .w(px(460.0))
        .rounded(theme::radius_xl())
        .bg(theme::panel_solid())
        .border_1()
        .border_color(theme::edge())
        .flex()
        .flex_col()
        .overflow_hidden()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .px(px(18.0))
                .pt(px(16.0))
                .pb(px(10.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w(px(0.0))
                        .child(
                            div()
                                .font_family(theme::FONT_DISPLAY)
                                .text_size(px(18.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme::text())
                                .truncate()
                                .child(inst.name.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(theme::muted())
                                .child(format!(
                                    "Minecraft {} · {}",
                                    inst.game_version,
                                    inst.loader
                                        .as_ref()
                                        .map(|l| l.kind.tag())
                                        .unwrap_or("vanilla")
                                )),
                        ),
                )
                .child(circle_button("drawer-close", "icons/close.svg", false).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.drawer_open = false;
                        cx.notify();
                    },
                ))),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .px(px(14.0))
                .pb(px(10.0))
                .border_b_1()
                .border_color(theme::edge())
                .overflow_hidden()
                .children(tabs.into_iter().map(|(tab, label)| {
                    let active = app.drawer.tab == tab;
                    div()
                        .id(SharedString::from(format!("dtab-{tab:?}")))
                        .px(px(9.0))
                        .h(px(28.0))
                        .flex()
                        .items_center()
                        .rounded(theme::radius_pill())
                        .bg(if active {
                            theme::accent_tint()
                        } else {
                            rgba(0x00000000).into()
                        })
                        .border_1()
                        .border_color(if active {
                            theme::accent_line()
                        } else {
                            rgba(0x00000000).into()
                        })
                        .font_family(theme::FONT_DISPLAY)
                        .text_size(px(11.0))
                        .text_color(if active {
                            theme::text()
                        } else {
                            theme::muted()
                        })
                        .cursor_pointer()
                        .hover(|s| s.text_color(theme::text()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.drawer.tab = tab;
                            if tab == DrawerTab::Look {
                                this.preload_all_backdrops(cx);
                            }
                            this.refresh_drawer_tab(cx);
                            cx.notify();
                        }))
                        .child(label)
                })),
        )
        .child(
            div()
                .flex_1()
                .min_h(px(0.0))
                .flex()
                .flex_col()
                .overflow_hidden()
                .child(match app.drawer.tab {
                    DrawerTab::Mods | DrawerTab::Textures | DrawerTab::Shaders => {
                        render_content_tab(app, &inst, cx)
                    }
                    DrawerTab::Worlds => render_worlds_tab(app, &inst, cx),
                    DrawerTab::Screenshots => render_screenshots_tab(app, &inst, cx),
                    DrawerTab::Look => render_look_tab(app, &inst, cx),
                    DrawerTab::Settings => render_settings_tab(app, &inst, cx),
                }),
        )
        .into_any_element()
}

fn render_content_tab(
    app: &LauncherApp,
    inst: &Instance,
    cx: &mut Context<LauncherApp>,
) -> AnyElement {
    let locale = app.locale();
    let Some(kind) = app.drawer.tab.content_kind() else {
        return div().into_any_element();
    };
    if kind == ContentKind::Mod && inst.loader.is_none() {
        return div()
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .child(empty_state(
                "Vanilla instance",
                "Switch to Fabric, NeoForge, Forge, or Quilt in Settings to install mods.",
            ))
            .into_any_element();
    }

    let needle = app.drawer.search_input.read(cx).value().trim().to_ascii_lowercase();
    let installed: Vec<_> = app
        .content
        .iter()
        .filter(|item| {
            item.kind == kind
                && (needle.is_empty() || item.title.to_ascii_lowercase().contains(&needle))
        })
        .cloned()
        .collect();
    let owned: HashSet<String> = app
        .content
        .iter()
        .filter_map(|i| i.project_id.clone())
        .collect();
    let available: Vec<_> = app
        .drawer
        .browse_hits
        .iter()
        .filter(|h| !owned.contains(&h.project_id))
        .cloned()
        .collect();
    let avail_count = available.len();
    let updates_count = app.drawer.updates.len();
    let needs_iris = kind == ContentKind::Shader
        && matches!(
            inst.loader.as_ref().map(|l| l.kind),
            Some(LoaderKind::Fabric | LoaderKind::Quilt | LoaderKind::Neoforge)
        )
        && !owned.contains("YL57xq9U");

    let sides: [(Option<Side>, &str); 4] = [
        (None, "Any"),
        (Some(Side::Client), "Client"),
        (Some(Side::Server), "Server"),
        (Some(Side::Both), "Both"),
    ];

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .p(px(14.0))
        .gap(px(12.0))
        .child(app.drawer.search_input.clone())
        .when(kind == ContentKind::Mod, |el| {
            el.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .children(sides.into_iter().map(|(s, label)| {
                        let active = app.drawer.browse_side == s;
                        div()
                            .id(SharedString::from(format!("mside-{label}")))
                            .px(px(10.0))
                            .h(px(26.0))
                            .flex()
                            .items_center()
                            .rounded(theme::radius_pill())
                            .bg(if active {
                                theme::accent_tint()
                            } else {
                                theme::well()
                            })
                            .border_1()
                            .border_color(if active {
                                theme::accent_line()
                            } else {
                                theme::edge()
                            })
                            .text_size(px(11.5))
                            .text_color(if active { theme::text() } else { theme::soft() })
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.drawer.browse_side = s;
                                this.refresh_drawer_tab(cx);
                            }))
                            .child(label)
                    })),
            )
        })
        .when(needs_iris, |el| {
            let installing_iris = app.content_progress.contains_key("YL57xq9U");
            el.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(theme::radius_m())
                    .bg(theme::raised())
                    .border_1()
                    .border_color(theme::edge_strong())
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(theme::soft())
                            .child(tr(locale, "drawer.needIris")),
                    )
                    .child(
                        primary_pill(
                            "install-iris-btn",
                            if installing_iris { "..." } else { "Install Iris" },
                            installing_iris,
                        )
                        .when(!installing_iris, |btn| {
                            btn.on_click(cx.listener(|this, _, _, cx| {
                                this.install_content("YL57xq9U".to_string(), cx);
                            }))
                        }),
                    ),
            )
        })
        .when(updates_count > 0, |el| {
            let inst_id = inst.id.clone();
            let updates = app.drawer.updates.clone();
            el.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(theme::radius_m())
                    .bg(theme::accent_tint())
                    .border_1()
                    .border_color(theme::accent_line())
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(theme::text())
                            .child(format!("{updates_count} update(s) available")),
                    )
                    .child(
                        primary_pill("update-all-btn", tr(locale, "drawer.updateAll"), false)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let Some(core) = this.core.clone() else {
                                    return;
                                };
                                let id = inst_id.clone();
                                let list = updates.clone();
                                cx.spawn(async move |this, cx| {
                                    for upd in list {
                                        let _ = core
                                            .spawn({
                                                let c = Arc::clone(&core);
                                                let id = id.clone();
                                                async move {
                                                    c.update_content(id, upd.file, upd.version_id).await
                                                }
                                            })
                                            .await;
                                    }
                                    let _ = this.update(cx, |app, cx| {
                                        app.drawer.updates.clear();
                                        app.load_instance_content(id, cx);
                                        cx.notify();
                                    });
                                })
                                .detach();
                            })),
                    ),
            )
        })
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(eyebrow(format!(
                    "{} ({})",
                    tr(locale, "drawer.installed"),
                    installed.len()
                )))
                .child(if app.content_loading {
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .children((0..3).map(|_| skeleton_box(px(420.0), px(38.0), theme::radius_s())))
                        .into_any_element()
                } else if installed.is_empty() {
                    div()
                        .text_size(px(12.5))
                        .text_color(theme::faint())
                        .py(px(6.0))
                        .child(tr(locale, "drawer.noneInstalled"))
                        .into_any_element()
                } else {
                    div()
                        .id("installed-scroll")
                        .flex()
                        .flex_col()
                        .max_h(px(180.0))
                        .overflow_y_scroll()
                        .gap(px(4.0))
                        .children(installed.into_iter().map(|item| {
                            let file_toggle = item.file.clone();
                            let file_remove = item.file.clone();
                            let item_for_menu = item.clone();
                            let next_enabled = !item.enabled;
                            div()
                                .id(SharedString::from(format!("inst-row-{}", item.file)))
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .px(px(10.0))
                                .py(px(7.0))
                                .rounded(theme::radius_s())
                                .bg(theme::raised())
                                .border_1()
                                .border_color(theme::edge())
                                .opacity(if item.enabled { 1.0 } else { 0.5 })
                                .on_mouse_down(
                                    MouseButton::Right,
                                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                        this.content_menu =
                                            Some((item_for_menu.clone(), event.position));
                                        this.content_menu_armed = false;
                                        cx.notify();
                                    }),
                                )
                                .child(avatar_badge(&item.title, px(24.0)))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .text_size(px(13.0))
                                        .text_color(theme::text())
                                        .truncate()
                                        .child(item.title),
                                )
                                .child(
                                    div()
                                        .id(SharedString::from(format!("tog-{}", item.file)))
                                        .px(px(8.0))
                                        .py(px(3.0))
                                        .rounded(theme::radius_pill())
                                        .bg(if item.enabled {
                                            theme::accent_tint()
                                        } else {
                                            theme::well()
                                        })
                                        .text_size(px(11.0))
                                        .text_color(theme::text())
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.toggle_content(
                                                file_toggle.clone(),
                                                next_enabled,
                                                cx,
                                            );
                                        }))
                                        .child(if item.enabled { "On" } else { "Off" }),
                                )
                                .child(
                                    circle_button(
                                        SharedString::from(format!("rm-{}", item.file)),
                                        "icons/close.svg",
                                        true,
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.remove_content(file_remove.clone(), cx);
                                    })),
                                )
                        }))
                        .into_any_element()
                }),
        )
        .child(eyebrow(tr(locale, "drawer.browse")))
        .child(if app.drawer.browse_loading && avail_count == 0 {
            div()
                .flex()
                .flex_col()
                .children((0..5).map(|_| skeleton_row()))
                .into_any_element()
        } else {
            let list_items = available;
            uniform_list(
                "drawer-browse-list",
                avail_count,
                cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                    let locale = this.locale();
                    range
                        .filter_map(|ix| {
                            let hit = list_items.get(ix)?;
                            let pid = hit.project_id.clone();
                            let installing = this.content_progress.contains_key(&pid);
                            Some(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .h(px(64.0))
                                    .border_b_1()
                                    .border_color(theme::edge())
                                    .child(avatar_badge(&hit.title, px(36.0)))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .gap(px(2.0))
                                            .child(
                                                div()
                                                    .text_size(px(13.5))
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(theme::text())
                                                    .truncate()
                                                    .child(hit.title.clone()),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.5))
                                                    .text_color(theme::muted())
                                                    .truncate()
                                                    .child(format!(
                                                        "{} · {}",
                                                        compact_number(hit.downloads),
                                                        hit.description
                                                    )),
                                            ),
                                    )
                                    .child(
                                        primary_pill(
                                            SharedString::from(format!("inst-c-{}", hit.project_id)),
                                            if installing {
                                                "..."
                                            } else {
                                                tr(locale, "common.install")
                                            },
                                            installing,
                                        )
                                        .when(!installing, |btn| {
                                            btn.on_click(cx.listener(move |this, _, _, cx| {
                                                this.install_content(pid.clone(), cx);
                                            }))
                                        }),
                                    )
                                    .into_any_element(),
                            )
                        })
                        .collect()
                }),
            )
            .track_scroll(app.drawer.browse_scroll.clone())
            .flex_1()
            .min_h(px(0.0))
            .into_any_element()
        })
        .into_any_element()
}

fn render_worlds_tab(
    app: &LauncherApp,
    inst: &Instance,
    cx: &mut Context<LauncherApp>,
) -> AnyElement {
    let locale = app.locale();
    if app.drawer.worlds_loading {
        return div()
            .p(px(16.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .children((0..4).map(|_| skeleton_box(px(420.0), px(52.0), theme::radius_m())))
            .into_any_element();
    }
    if app.drawer.worlds.is_empty() {
        return empty_state(tr(locale, "worlds.empty"), "Saved worlds will appear here.")
            .into_any_element();
    }
    let inst_id = inst.id.clone();
    div()
        .id("worlds-scroll")
        .flex_1()
        .overflow_y_scroll()
        .p(px(14.0))
        .flex()
        .flex_col()
        .gap(px(8.0))
        .children(app.drawer.worlds.iter().map(|world| {
            let open_id = inst_id.clone();
            let trash_id = inst_id.clone();
            let folder_open = world.folder.clone();
            let folder_trash = world.folder.clone();
            let armed = app.drawer.trash_armed.as_deref() == Some(world.folder.as_str());
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .p(px(10.0))
                .rounded(theme::radius_m())
                .bg(theme::raised())
                .border_1()
                .border_color(theme::edge())
                .child(avatar_badge(&world.folder, px(36.0)))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_size(px(13.5))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme::text())
                        .truncate()
                        .child(world.folder.clone()),
                )
                .child(
                    circle_button(
                        SharedString::from(format!("wopen-{}", world.folder)),
                        "icons/folder.svg",
                        false,
                    )
                    .on_click(cx.listener(move |this, _, _, _| {
                        if let Some(core) = &this.core {
                            let _ = core.open_library_item(&open_id, "saves", &folder_open);
                        }
                    })),
                )
                .child(
                    circle_button(
                        SharedString::from(format!("wdel-{}", world.folder)),
                        if armed {
                            "icons/check.svg"
                        } else {
                            "icons/close.svg"
                        },
                        armed,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.drawer.trash_armed.as_deref() != Some(folder_trash.as_str()) {
                            this.drawer.trash_armed = Some(folder_trash.clone());
                            cx.notify();
                            return;
                        }
                        this.drawer.trash_armed = None;
                        if let Some(core) = this.core.clone() {
                            let tid = trash_id.clone();
                            let folder = folder_trash.clone();
                            cx.spawn(async move |this, cx| {
                                let _ = core
                                    .spawn({
                                        let c = Arc::clone(&core);
                                        async move {
                                            c.trash_library_item(tid, "saves".to_string(), folder).await
                                        }
                                    })
                                    .await;
                                let _ = this.update(cx, |app, cx| app.refresh_drawer_tab(cx));
                            })
                            .detach();
                        }
                    })),
                )
        }))
        .into_any_element()
}

fn render_screenshots_tab(
    app: &LauncherApp,
    inst: &Instance,
    cx: &mut Context<LauncherApp>,
) -> AnyElement {
    let locale = app.locale();
    if app.drawer.screenshots_loading {
        return div()
            .p(px(16.0))
            .flex()
            .flex_wrap()
            .gap(px(10.0))
            .children((0..4).map(|_| skeleton_box(px(200.0), px(112.0), theme::radius_m())))
            .into_any_element();
    }
    if app.drawer.screenshots.is_empty() {
        return empty_state(
            tr(locale, "screenshots.empty"),
            "Press F2 in Minecraft to capture screenshots.",
        )
        .into_any_element();
    }
    let inst_id = inst.id.clone();
    div()
        .id("shots-scroll")
        .flex_1()
        .overflow_y_scroll()
        .p(px(14.0))
        .flex()
        .flex_wrap()
        .gap(px(10.0))
        .children(app.drawer.screenshots.iter().map(|shot| {
            let open_id = inst_id.clone();
            let name_open = shot.name.clone();
            let preview_path = shot.thumbnail.clone().unwrap_or_else(|| shot.path.clone());
            div()
                .id(SharedString::from(format!("shot-{}", shot.name)))
                .relative()
                .w(px(206.0))
                .h(px(116.0))
                .rounded(theme::radius_m())
                .overflow_hidden()
                .bg(theme::well())
                .border_1()
                .border_color(theme::edge())
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, _| {
                    if let Some(core) = &this.core {
                        let _ = core.open_library_item(&open_id, "screenshots", &name_open);
                    }
                }))
                .child(img(preview_path).size_full().object_fit(gpui::ObjectFit::Cover))
        }))
        .into_any_element()
}

fn render_look_tab(
    app: &LauncherApp,
    inst: &Instance,
    cx: &mut Context<LauncherApp>,
) -> AnyElement {
    let locale = app.locale();
    let inst_id = inst.id.clone();
    let current_block = block_for(&inst.id, &inst.game_version, inst.block.as_deref());
    let auto_block = automatic_block(&inst.id, &inst.game_version);
    let block_query = app.drawer.block_search_input.read(cx).value().trim().to_ascii_lowercase();

    div()
        .id("look-scroll")
        .flex_1()
        .overflow_y_scroll()
        .p(px(14.0))
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            segmented_bar()
                .child(
                    segmented_btn(
                        "look-art",
                        tr(locale, "look.background"),
                        app.drawer.look_sub == LookSubTab::Art,
                        cx.listener(|this, _, _, cx| {
                            this.drawer.look_sub = LookSubTab::Art;
                            cx.notify();
                        }),
                    )
                    .flex_1(),
                )
                .child(
                    segmented_btn(
                        "look-block",
                        tr(locale, "look.block"),
                        app.drawer.look_sub == LookSubTab::Block,
                        cx.listener(|this, _, _, cx| {
                            this.drawer.look_sub = LookSubTab::Block;
                            cx.notify();
                        }),
                    )
                    .flex_1(),
                ),
        )
        .child(match app.drawer.look_sub {
            LookSubTab::Art => {
                let block_keep = inst.block.clone();
                let id_auto = inst_id.clone();
                let block_auto = block_keep.clone();
                let auto_asset = crate::ui::art::background_for(&inst.game_version, None);
                let auto_img = app.backdrop_cache.get(&(auto_asset, true)).cloned();
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(10.0))
                    .child(
                        div()
                            .id("bg-auto")
                            .relative()
                            .w(px(206.0))
                            .h(px(96.0))
                            .rounded(theme::radius_m())
                            .overflow_hidden()
                            .bg(theme::well())
                            .border_2()
                            .border_color(if inst.background.is_none() {
                                theme::accent()
                            } else {
                                theme::edge()
                            })
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.set_instance_look(id_auto.clone(), block_auto.clone(), None, cx);
                            }))
                            .when_some(auto_img, |el, image| {
                                el.child(img(image).size_full().object_fit(gpui::ObjectFit::Cover))
                            })
                            .child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .bg(rgba(0x03000055))
                                    .flex()
                                    .items_end()
                                    .justify_between()
                                    .p(px(10.0))
                                    .child(
                                        div()
                                            .font_family(theme::FONT_DISPLAY)
                                            .text_size(px(12.0))
                                            .text_color(theme::text())
                                            .child(tr(locale, "look.auto")),
                                    )
                                    .when(inst.background.is_none(), |el| {
                                        el.child(svg_icon("icons/check.svg", px(14.0), theme::accent()))
                                    }),
                            ),
                    )
                    .children(BACKGROUNDS.iter().map(|entry| {
                        let active = inst.background.as_deref() == Some(entry.key);
                        let id = inst_id.clone();
                        let bk = block_keep.clone();
                        let key = entry.key.to_string();
                        let preview = app.backdrop_cache.get(&(entry.asset, true)).cloned();
                        div()
                            .id(SharedString::from(format!("bg-{}", entry.key)))
                            .relative()
                            .w(px(206.0))
                            .h(px(96.0))
                            .rounded(theme::radius_m())
                            .overflow_hidden()
                            .bg(theme::well())
                            .border_2()
                            .border_color(if active { theme::accent() } else { theme::edge() })
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.set_instance_look(id.clone(), bk.clone(), Some(key.clone()), cx);
                            }))
                            .when_some(preview, |el, image| {
                                el.child(img(image).size_full().object_fit(gpui::ObjectFit::Cover))
                            })
                            .child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .bg(rgba(0x03000055))
                                    .flex()
                                    .items_end()
                                    .justify_between()
                                    .p(px(10.0))
                                    .child(
                                        div()
                                            .font_family(theme::FONT_DISPLAY)
                                            .text_size(px(11.5))
                                            .text_color(theme::text())
                                            .child(entry.label),
                                    )
                                    .when(active, |el| {
                                        el.child(svg_icon("icons/check.svg", px(14.0), theme::accent()))
                                    }),
                            )
                    }))
                    .into_any_element()
            }
            LookSubTab::Block => {
                let bg_keep = inst.background.clone();
                let id_auto = inst_id.clone();
                let bg_auto = bg_keep.clone();
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .p(px(12.0))
                            .rounded(theme::radius_m())
                            .bg(theme::well())
                            .border_1()
                            .border_color(theme::edge())
                            .child(
                                div()
                                    .w(px(54.0))
                                    .h(px(54.0))
                                    .child(
                                        img(app.tile_image_for(current_block))
                                            .size_full()
                                            .object_fit(gpui::ObjectFit::Contain),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .font_family(theme::FONT_DISPLAY)
                                            .text_size(px(14.0))
                                            .text_color(theme::text())
                                            .child(if inst.block.is_some() {
                                                current_block.label
                                            } else {
                                                tr(locale, "look.auto")
                                            }),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(theme::muted())
                                            .child(auto_block.label),
                                    ),
                            )
                            .when(inst.block.is_some(), |el| {
                                el.child(outline_pill("blk-reset", "Auto", false).on_click(
                                    cx.listener(move |this, _, _, cx| {
                                        this.set_instance_look(
                                            id_auto.clone(),
                                            None,
                                            bg_auto.clone(),
                                            cx,
                                        );
                                    }),
                                ))
                            }),
                    )
                    .child(app.drawer.block_search_input.clone())
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(8.0))
                            .children(
                                BLOCK_CATALOG
                                    .iter()
                                    .filter(|b| {
                                        block_query.is_empty()
                                            || b.label.to_ascii_lowercase().contains(&block_query)
                                    })
                                    .map(|block| {
                                        let active = inst.block.as_deref() == Some(block.id);
                                        let id = inst_id.clone();
                                        let bg = bg_keep.clone();
                                        let bid = block.id.to_string();
                                        div()
                                            .id(SharedString::from(format!("blk-{}", block.id)))
                                            .flex()
                                            .flex_col()
                                            .items_center()
                                            .justify_center()
                                            .w(px(78.0))
                                            .h(px(78.0))
                                            .rounded(theme::radius_m())
                                            .bg(if active {
                                                theme::accent_tint()
                                            } else {
                                                theme::raised()
                                            })
                                            .border_1()
                                            .border_color(if active {
                                                theme::accent()
                                            } else {
                                                theme::edge()
                                            })
                                            .cursor_pointer()
                                            .hover(|s| s.bg(theme::raised_hover()))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.set_instance_look(
                                                    id.clone(),
                                                    Some(bid.clone()),
                                                    bg.clone(),
                                                    cx,
                                                );
                                            }))
                                            .child(
                                                div()
                                                    .w(px(48.0))
                                                    .h(px(48.0))
                                                    .child(
                                                        img(app.tile_image_for(*block))
                                                            .size_full()
                                                            .object_fit(gpui::ObjectFit::Contain),
                                                    ),
                                            )
                                    }),
                            ),
                    )
                    .into_any_element()
            }
        })
        .into_any_element()
}

fn render_settings_tab(
    app: &LauncherApp,
    inst: &Instance,
    cx: &mut Context<LauncherApp>,
) -> AnyElement {
    let locale = app.locale();
    let inst_id = inst.id.clone();
    let busy = app.is_busy(&inst.id);
    let mem_display = if app.drawer.custom_memory {
        format_gb(app.drawer.memory_mb)
    } else {
        format_gb(app.memory_for(inst))
    };

    let loaders: [(Option<LoaderKind>, &str); 5] = [
        (None, "Vanilla"),
        (Some(LoaderKind::Fabric), "Fabric"),
        (Some(LoaderKind::Neoforge), "NeoForge"),
        (Some(LoaderKind::Forge), "Forge"),
        (Some(LoaderKind::Quilt), "Quilt"),
    ];

    let version_dirty = app.drawer.target_game != inst.game_version
        || app.drawer.target_loader != inst.loader.as_ref().map(|l| l.kind)
        || (app.drawer.target_loader.is_some()
            && app.drawer.target_loader_ver
                != inst
                    .loader
                    .as_ref()
                    .map(|l| l.version.as_str())
                    .unwrap_or(""));

    let id_rename = inst_id.clone();
    let id_mem_auto = inst_id.clone();
    let id_mem_dec = inst_id.clone();
    let id_mem_inc = inst_id.clone();
    let id_ver = inst_id.clone();
    let id_hooks = inst_id.clone();
    let id_notes = inst_id.clone();
    let id_zip = inst_id.clone();
    let id_mrpack = inst_id.clone();
    let id_folder = inst_id.clone();
    let id_delete = inst_id.clone();
    let inst_dup = inst.clone();

    div()
        .id("inst-settings-scroll")
        .flex_1()
        .overflow_y_scroll()
        .p(px(16.0))
        .flex()
        .flex_col()
        .gap(px(18.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(eyebrow(tr(locale, "instance.general")))
                .child(
                    group_card()
                        .child(
                            group_row_stacked(false)
                                .child(div().text_size(px(12.5)).text_color(theme::muted()).child(tr(locale, "instance.name")))
                                .child(
                                    div()
                                        .flex()
                                        .gap(px(8.0))
                                        .child(div().flex_1().child(app.drawer.name_input.clone()))
                                        .child(
                                            outline_pill("inst-save-name", tr(locale, "common.save"), false)
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    let name = this.drawer.name_input.read(cx).value().to_string();
                                                    this.rename_instance(id_rename.clone(), name, cx);
                                                })),
                                        ),
                                ),
                        )
                        .child(
                            group_row_stacked(true)
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(div().text_size(px(12.5)).text_color(theme::muted()).child("Minecraft"))
                                        .child(
                                            div()
                                                .id("drw-mc-ver")
                                                .w(px(190.0))
                                                .h(px(34.0))
                                                .px(px(12.0))
                                                .rounded(theme::radius_pill())
                                                .bg(theme::well())
                                                .border_1()
                                                .border_color(theme::edge())
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .text_size(px(13.0))
                                                .cursor_pointer()
                                                .hover(|s| s.border_color(theme::edge_strong()))
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(|this, event: &MouseDownEvent, _, cx| {
                                                        this.open_dropdown = Some(OpenDropdown {
                                                            target: DropdownTarget::DrawerGameVersion,
                                                            position: event.position,
                                                            width: px(190.0),
                                                        });
                                                        cx.notify();
                                                    }),
                                                )
                                                .child(app.drawer.target_game.clone())
                                                .child(svg_icon("icons/chevron-down.svg", px(12.0), theme::muted())),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .gap(px(6.0))
                                        .children(loaders.into_iter().map(|(kind, label)| {
                                            let active = app.drawer.target_loader == kind;
                                            div()
                                                .id(SharedString::from(format!("iload-{label}")))
                                                .px(px(10.0))
                                                .py(px(5.0))
                                                .rounded(theme::radius_pill())
                                                .bg(if active {
                                                    theme::accent_tint()
                                                } else {
                                                    theme::well()
                                                })
                                                .border_1()
                                                .border_color(if active {
                                                    theme::accent_line()
                                                } else {
                                                    theme::edge()
                                                })
                                                .text_size(px(12.0))
                                                .text_color(theme::text())
                                                .cursor_pointer()
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.drawer.target_loader = kind;
                                                    if let Some(core) = this.core.clone() {
                                                        this.drawer.load_version_options(core, cx);
                                                    }
                                                }))
                                                .child(label)
                                        })),
                                )
                                .when(
                                    app.drawer.target_loader.is_some()
                                        && !app.drawer.loader_versions.is_empty(),
                                    |el| {
                                        el.child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .child(div().text_size(px(12.5)).text_color(theme::muted()).child("Loader version"))
                                                .child(
                                                    div()
                                                        .id("drw-ldr-ver")
                                                        .w(px(190.0))
                                                        .h(px(34.0))
                                                        .px(px(12.0))
                                                        .rounded(theme::radius_pill())
                                                        .bg(theme::well())
                                                        .border_1()
                                                        .border_color(theme::edge())
                                                        .flex()
                                                        .items_center()
                                                        .justify_between()
                                                        .text_size(px(12.5))
                                                        .cursor_pointer()
                                                        .hover(|s| s.border_color(theme::edge_strong()))
                                                        .on_mouse_down(
                                                            MouseButton::Left,
                                                            cx.listener(|this, event: &MouseDownEvent, _, cx| {
                                                                this.open_dropdown = Some(OpenDropdown {
                                                                    target: DropdownTarget::DrawerLoaderVersion,
                                                                    position: event.position,
                                                                    width: px(190.0),
                                                                });
                                                                cx.notify();
                                                            }),
                                                        )
                                                        .child(div().truncate().child(app.drawer.target_loader_ver.clone()))
                                                        .child(svg_icon("icons/chevron-down.svg", px(12.0), theme::muted())),
                                                ),
                                        )
                                    },
                                )
                                .when(app.drawer.lwjgl_info.is_some(), |el| {
                                    let lwjgl_label = app
                                        .drawer
                                        .target_lwjgl
                                        .clone()
                                        .unwrap_or_else(|| {
                                            format!(
                                                "Default ({})",
                                                app.drawer
                                                    .lwjgl_info
                                                    .as_ref()
                                                    .and_then(|i| i.default.as_deref())
                                                    .unwrap_or("auto")
                                            )
                                        });
                                    el.child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .child(div().text_size(px(12.5)).text_color(theme::muted()).child("LWJGL"))
                                            .child(
                                                div()
                                                    .id("drw-lwjgl")
                                                    .w(px(190.0))
                                                    .h(px(34.0))
                                                    .px(px(12.0))
                                                    .rounded(theme::radius_pill())
                                                    .bg(theme::well())
                                                    .border_1()
                                                    .border_color(theme::edge())
                                                    .flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .text_size(px(12.5))
                                                    .cursor_pointer()
                                                    .hover(|s| s.border_color(theme::edge_strong()))
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        cx.listener(|this, event: &MouseDownEvent, _, cx| {
                                                            this.open_dropdown = Some(OpenDropdown {
                                                                target: DropdownTarget::DrawerLwjgl,
                                                                position: event.position,
                                                                width: px(190.0),
                                                            });
                                                            cx.notify();
                                                        }),
                                                    )
                                                    .child(div().truncate().child(lwjgl_label))
                                                    .child(svg_icon("icons/chevron-down.svg", px(12.0), theme::muted())),
                                            ),
                                    )
                                })
                                .when(version_dirty, |el| {
                                    el.child(
                                        primary_pill("apply-versions", "Apply version changes", busy)
                                            .when(!busy, |btn| {
                                                btn.on_click(cx.listener(move |this, _, _, cx| {
                                                    let loader = this.drawer.target_loader.map(|k| Loader {
                                                        kind: k,
                                                        version: this.drawer.target_loader_ver.clone(),
                                                    });
                                                    this.change_instance_versions(
                                                        id_ver.clone(),
                                                        this.drawer.target_game.clone(),
                                                        loader,
                                                        this.drawer.target_lwjgl.clone(),
                                                        cx,
                                                    );
                                                }))
                                            }),
                                    )
                                }),
                        )
                        .child(
                            group_row(true)
                                .child(div().child(tr(locale, "instance.memory")))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(
                                            div()
                                                .font_family(theme::FONT_MONO)
                                                .text_size(px(13.0))
                                                .child(format!("{mem_display} GB")),
                                        )
                                        .when(app.drawer.custom_memory, |el| {
                                            el.child(circle_button("imem-dec", "icons/chevron-left.svg", false).on_click(
                                                cx.listener(move |this, _, _, cx| {
                                                    this.drawer.memory_mb =
                                                        this.drawer.memory_mb.saturating_sub(512).max(1024);
                                                    this.set_instance_memory(
                                                        id_mem_dec.clone(),
                                                        Some(this.drawer.memory_mb),
                                                        cx,
                                                    );
                                                }),
                                            ))
                                            .child(circle_button("imem-inc", "icons/chevron-right.svg", false).on_click(
                                                cx.listener(move |this, _, _, cx| {
                                                    this.drawer.memory_mb =
                                                        (this.drawer.memory_mb + 512).min(32768);
                                                    this.set_instance_memory(
                                                        id_mem_inc.clone(),
                                                        Some(this.drawer.memory_mb),
                                                        cx,
                                                    );
                                                }),
                                            ))
                                        })
                                        .child(
                                            outline_pill(
                                                "imem-mode",
                                                if app.drawer.custom_memory {
                                                    tr(locale, "memory.custom")
                                                } else {
                                                    tr(locale, "memory.auto")
                                                },
                                                false,
                                            )
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.drawer.custom_memory = !this.drawer.custom_memory;
                                                let val = this
                                                    .drawer
                                                    .custom_memory
                                                    .then_some(this.drawer.memory_mb);
                                                this.set_instance_memory(id_mem_auto.clone(), val, cx);
                                            })),
                                        ),
                                ),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(eyebrow(tr(locale, "hooks.title")))
                .child(
                    group_card()
                        .child(
                            group_row_stacked(false)
                                .child(div().text_size(px(12.0)).text_color(theme::muted()).child(tr(locale, "hooks.preLaunch")))
                                .child(app.drawer.pre_launch_input.clone()),
                        )
                        .child(
                            group_row_stacked(true)
                                .child(div().text_size(px(12.0)).text_color(theme::muted()).child(tr(locale, "hooks.postExit")))
                                .child(app.drawer.post_exit_input.clone()),
                        )
                        .child(
                            group_row_stacked(true)
                                .child(div().text_size(px(12.0)).text_color(theme::muted()).child(tr(locale, "hooks.wrapper")))
                                .child(app.drawer.wrapper_input.clone())
                                .child(
                                    outline_pill("save-hooks", tr(locale, "common.save"), false)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let hooks = Hooks {
                                                pre_launch: this.drawer.pre_launch_input.read(cx).value().to_string(),
                                                post_exit: this.drawer.post_exit_input.read(cx).value().to_string(),
                                                wrapper: this.drawer.wrapper_input.read(cx).value().to_string(),
                                            };
                                            this.save_instance_hooks(id_hooks.clone(), hooks, cx);
                                        })),
                                ),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(eyebrow(tr(locale, "notes.title")))
                .child(
                    group_card().child(
                        group_row_stacked(false)
                            .child(app.drawer.notes_input.clone())
                            .child(
                                outline_pill("save-notes", tr(locale, "common.save"), false)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let notes = this.drawer.notes_input.read(cx).value().to_string();
                                        this.save_instance_notes(id_notes.clone(), notes, cx);
                                    })),
                            ),
                    ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(eyebrow(tr(locale, "instance.backup")))
                .child(
                    group_card()
                        .child(
                            group_row(false)
                                .child(div().child(tr(locale, "instance.duplicate")))
                                .child(
                                    outline_pill("inst-dup", tr(locale, "instance.duplicate"), false)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.duplicating = Some(inst_dup.clone());
                                            this.modals.dup_name.update(cx, |i, cx| {
                                                i.set_value(format!("{} Copy", inst_dup.name), cx);
                                            });
                                            cx.notify();
                                        })),
                                ),
                        )
                        .child(
                            group_row(true)
                                .child(div().child(tr(locale, "instance.exportTitle")))
                                .child(
                                    div()
                                        .flex()
                                        .gap(px(6.0))
                                        .child(outline_pill("inst-exp-zip", "ZIP", false).on_click(
                                            cx.listener(move |this, _, _, cx| {
                                                this.export_instance(id_zip.clone(), "zip", cx);
                                            }),
                                        ))
                                        .child(outline_pill("inst-exp-mr", ".mrpack", false).on_click(
                                            cx.listener(move |this, _, _, cx| {
                                                this.export_instance(id_mrpack.clone(), "mrpack", cx);
                                            }),
                                        )),
                                ),
                        )
                        .child(
                            group_row(true)
                                .child(div().child(tr(locale, "instance.folder")))
                                .child(
                                    outline_pill("inst-open-dir", tr(locale, "settings.open"), false)
                                        .on_click(cx.listener(move |this, _, _, _| {
                                            if let Some(core) = &this.core {
                                                let _ = core.open_instance_dir(&id_folder);
                                            }
                                        })),
                                ),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(eyebrow(tr(locale, "instance.dangerZone")))
                .child(
                    group_card().child(
                        group_row(false)
                            .child(div().text_color(theme::danger()).child(tr(locale, "instance.delete")))
                            .child(
                                outline_pill(
                                    "inst-del",
                                    if app.drawer.delete_armed {
                                        tr(locale, "instance.confirmDelete")
                                    } else {
                                        tr(locale, "instance.delete")
                                    },
                                    true,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if !this.drawer.delete_armed {
                                        this.drawer.delete_armed = true;
                                        cx.notify();
                                    } else {
                                        this.drawer.delete_armed = false;
                                        this.delete_instance(id_delete.clone(), cx);
                                    }
                                })),
                            ),
                    ),
                ),
        )
        .into_any_element()
}

pub fn render_content_menu(app: &LauncherApp, cx: &mut Context<LauncherApp>) -> AnyElement {
    let Some((item, pos)) = app.content_menu.clone() else {
        return div().into_any_element();
    };
    let inst_id = app.selected_id.clone().unwrap_or_default();
    let left = pos.x.max(px(12.0)).min(px(960.0));
    let top = pos.y.max(px(60.0)).min(px(520.0));
    let pid = item.project_id.clone();
    let file_reveal = item.file.clone();
    let file_toggle = item.file.clone();
    let file_remove = item.file.clone();
    let next_enabled = !item.enabled;

    div()
        .id("content-menu-backdrop")
        .absolute()
        .inset_0()
        .occlude()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.content_menu = None;
                this.content_menu_armed = false;
                cx.notify();
            }),
        )
        .child(
            div()
                .id("content-menu-card")
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .absolute()
                .left(left)
                .top(top)
                .w(px(220.0))
                .p(px(6.0))
                .rounded(theme::radius_m())
                .bg(theme::panel_solid())
                .border_1()
                .border_color(theme::edge_strong())
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .px(px(10.0))
                        .py(px(6.0))
                        .text_size(px(12.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme::muted())
                        .truncate()
                        .child(item.title),
                )
                .when_some(pid, |el, project_id| {
                    el.child(cmenu_item("cm-modrinth", "Open on Modrinth", false, cx.listener(
                        move |this, _, _, cx| {
                            this.content_menu = None;
                            if let Some(core) = &this.core {
                                let _ = core.open_modrinth_project(&project_id);
                            }
                            cx.notify();
                        },
                    )))
                })
                .child(cmenu_item("cm-reveal", "Reveal in Finder", false, cx.listener(
                    move |this, _, _, cx| {
                        this.content_menu = None;
                        if let Some(core) = &this.core {
                            let _ = core.reveal_content(&inst_id, &file_reveal);
                        }
                        cx.notify();
                    },
                )))
                .child(cmenu_item(
                    "cm-toggle",
                    if item.enabled { "Disable" } else { "Enable" },
                    false,
                    cx.listener(move |this, _, _, cx| {
                        this.content_menu = None;
                        this.toggle_content(file_toggle.clone(), next_enabled, cx);
                    }),
                ))
                .child(div().h(px(1.0)).my(px(4.0)).bg(theme::edge()))
                .child(cmenu_item(
                    "cm-remove",
                    if app.content_menu_armed {
                        "Confirm uninstall"
                    } else {
                        "Uninstall"
                    },
                    true,
                    cx.listener(move |this, _, _, cx| {
                        if !this.content_menu_armed {
                            this.content_menu_armed = true;
                            cx.notify();
                        } else {
                            this.content_menu = None;
                            this.content_menu_armed = false;
                            this.remove_content(file_remove.clone(), cx);
                        }
                    }),
                )),
        )
        .into_any_element()
}

fn cmenu_item(
    id: &'static str,
    label: &'static str,
    danger: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .h(px(32.0))
        .px(px(10.0))
        .rounded(theme::radius_s())
        .text_size(px(13.0))
        .text_color(if danger { theme::danger() } else { theme::text() })
        .cursor_pointer()
        .hover(|s| s.bg(theme::raised_hover()))
        .on_click(on_click)
        .child(label)
}
