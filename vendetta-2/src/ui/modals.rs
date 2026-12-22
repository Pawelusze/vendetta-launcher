use crate::app::{DropdownTarget, LauncherApp, MainView, OpenDropdown};
use crate::ui::art::background_for;
use crate::ui::i18n::{format_gb, tr};
use crate::ui::theme;
use crate::ui::widgets::{
    TextInput, TextInputEvent, checkbox_row, circle_button, eyebrow, group_card, group_row,
    group_row_stacked, outline_pill, primary_pill, segmented_bar, segmented_btn, svg_icon,
};
use gpui::{
    AnyElement, AppContext, Context, Entity, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, ParentElement, SharedString, StatefulInteractiveElement, Styled, StyledImage,
    div, img, prelude::FluentBuilder, px, rgba,
};
use vendetta::core::{GlobalSettings, LoaderKind, Part, Settings};

pub struct ModalsState {
    pub new_name: Entity<TextInput>,
    pub new_version: String,
    pub new_loader: Option<LoaderKind>,
    pub new_snapshots: bool,
    pub creating: bool,
    pub setup_step: usize,
    pub set_jvm_args: Entity<TextInput>,
    pub set_java_path: Entity<TextInput>,
    pub set_client_id: Entity<TextInput>,
    pub set_width: Entity<TextInput>,
    pub set_height: Entity<TextInput>,
    pub dup_name: Entity<TextInput>,
    pub dup_parts: [bool; 7],
}

const DUP_PARTS: [(Part, &str); 7] = [
    (Part::Worlds, "Worlds"),
    (Part::Servers, "Servers"),
    (Part::Mods, "Mods"),
    (Part::Textures, "Textures"),
    (Part::Shaders, "Shaders"),
    (Part::Settings, "Settings"),
    (Part::Screenshots, "Screenshots"),
];

impl ModalsState {
    pub fn new(cx: &mut Context<LauncherApp>) -> Self {
        let new_name = cx.new(|cx| TextInput::new("Instance name", cx).with_max_len(48));
        cx.subscribe(&new_name, |this, _, event, cx| {
            if let TextInputEvent::Submit(val) = event {
                let ver = this.modals.new_version.clone();
                if !ver.is_empty() {
                    let name = if val.trim().is_empty() {
                        format!("Minecraft {ver}")
                    } else {
                        val.trim().to_string()
                    };
                    let loader = this.modals.new_loader;
                    this.create_instance(name, ver, loader, cx);
                }
            }
        })
        .detach();

        Self {
            new_name,
            new_version: "1.21.4".to_string(),
            new_loader: None,
            new_snapshots: false,
            creating: false,
            setup_step: 0,
            set_jvm_args: cx.new(|cx| TextInput::new("-XX:+UseG1GC", cx).with_max_len(256)),
            set_java_path: cx.new(|cx| TextInput::new("Automatic", cx).with_max_len(256)),
            set_client_id: cx.new(|cx| TextInput::new("Optional Azure Client ID", cx).with_max_len(64)),
            set_width: cx.new(|cx| TextInput::new("854", cx).numeric().with_max_len(4)),
            set_height: cx.new(|cx| TextInput::new("480", cx).numeric().with_max_len(4)),
            dup_name: cx.new(|cx| TextInput::new("Instance copy", cx).with_max_len(48)),
            dup_parts: [true; 7],
        }
    }

    pub fn set_default_version(&mut self, version: &str) {
        if !version.is_empty() {
            self.new_version = version.to_string();
        }
    }

    pub fn sync_from_settings(&mut self, settings: &Settings, cx: &mut Context<LauncherApp>) {
        self.set_jvm_args
            .update(cx, |i, cx| i.set_value(settings.jvm_args.clone(), cx));
        self.set_java_path
            .update(cx, |i, cx| i.set_value(settings.java_path.clone(), cx));
        self.set_client_id
            .update(cx, |i, cx| i.set_value(settings.ms_client_id.clone(), cx));
        let w = if settings.game_width > 0 {
            settings.game_width.to_string()
        } else {
            String::new()
        };
        let h = if settings.game_height > 0 {
            settings.game_height.to_string()
        } else {
            String::new()
        };
        self.set_width.update(cx, |i, cx| i.set_value(w, cx));
        self.set_height.update(cx, |i, cx| i.set_value(h, cx));
    }

    pub fn build_global_settings(&self, base: &Settings, cx: &gpui::App) -> GlobalSettings {
        let width = self.set_width.read(cx).value().parse::<u32>().unwrap_or(0);
        let height = self.set_height.read(cx).value().parse::<u32>().unwrap_or(0);
        GlobalSettings {
            memory_auto: base.memory_auto,
            memory_mb: base.memory_mb,
            jvm_args: self.set_jvm_args.read(cx).value().to_string(),
            java_path: self.set_java_path.read(cx).value().to_string(),
            ms_client_id: self.set_client_id.read(cx).value().to_string(),
            language: base.language.clone(),
            open_console: base.open_console,
            minimize_on_launch: base.minimize_on_launch,
            game_width: width,
            game_height: height,
            game_theme: base.game_theme,
        }
    }
}

pub fn render_new_instance_modal(app: &LauncherApp, cx: &mut Context<LauncherApp>) -> AnyElement {
    let locale = app.locale();
    let versions: Vec<String> = app
        .catalog
        .as_ref()
        .map(|cat| {
            cat.versions
                .iter()
                .filter(|v| app.modals.new_snapshots || v.kind == "release")
                .map(|v| v.id.clone())
                .collect()
        })
        .unwrap_or_else(|| vec![app.modals.new_version.clone()]);
    let idx = versions
        .iter()
        .position(|v| v == &app.modals.new_version)
        .unwrap_or(0);
    let art = background_for(&app.modals.new_version, None);
    let art_img = app.backdrop_cache.get(&(art, true)).cloned();
    let loaders: [(Option<LoaderKind>, &str); 5] = [
        (None, "Vanilla"),
        (Some(LoaderKind::Fabric), "Fabric"),
        (Some(LoaderKind::Neoforge), "NeoForge"),
        (Some(LoaderKind::Forge), "Forge"),
        (Some(LoaderKind::Quilt), "Quilt"),
    ];
    let versions_prev = versions.clone();
    let versions_next = versions.clone();

    div()
        .id("new-inst-backdrop")
        .absolute()
        .inset_0()
        .occlude()
        .bg(theme::scrim())
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.creating_open = false;
                cx.notify();
            }),
        )
        .child(
            div()
                .id("new-inst-card")
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .w(px(528.0))
                .rounded(px(28.0))
                .bg(theme::bg())
                .border_1()
                .border_color(theme::edge())
                .overflow_hidden()
                .flex()
                .flex_col()
                .child(
                    div()
                        .relative()
                        .h(px(148.0))
                        .w_full()
                        .bg(theme::well())
                        .overflow_hidden()
                        .when_some(art_img, |el, image| {
                            el.child(img(image).size_full().object_fit(gpui::ObjectFit::Cover))
                        })
                        .child(
                            div()
                                .absolute()
                                .inset_0()
                                .bg(rgba(0x03000066))
                                .flex()
                                .flex_col()
                                .justify_between()
                                .p(px(16.0))
                                .child(
                                    div()
                                        .flex()
                                        .justify_between()
                                        .items_center()
                                        .child(eyebrow(tr(locale, "new.title")))
                                        .child(circle_button("new-close", "icons/close.svg", false).on_click(
                                            cx.listener(|this, _, _, cx| {
                                                this.creating_open = false;
                                                cx.notify();
                                            }),
                                        )),
                                )
                                .child(app.modals.new_name.clone()),
                        ),
                )
                .child(
                    div()
                        .p(px(20.0))
                        .flex()
                        .flex_col()
                        .gap(px(16.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(eyebrow(tr(locale, "new.version")))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(10.0))
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(6.0))
                                                .p(px(4.0))
                                                .rounded(theme::radius_pill())
                                                .bg(theme::raised())
                                                .border_1()
                                                .border_color(theme::edge())
                                                .child(circle_button("ver-prev", "icons/chevron-left.svg", false).on_click(
                                                    cx.listener(move |this, _, _, cx| {
                                                        if idx > 0 {
                                                            let next = versions_prev[idx - 1].clone();
                                                            let bg = background_for(&next, None);
                                                            this.ensure_backdrop(bg, true, cx);
                                                            this.modals.new_version = next;
                                                            cx.notify();
                                                        }
                                                    }),
                                                ))
                                                .child(
                                                    div()
                                                        .id("new-ver-pick")
                                                        .flex()
                                                        .items_center()
                                                        .gap(px(6.0))
                                                        .px(px(10.0))
                                                        .font_family(theme::FONT_MONO)
                                                        .text_size(px(13.5))
                                                        .text_color(theme::text())
                                                        .cursor_pointer()
                                                        .on_mouse_down(
                                                            MouseButton::Left,
                                                            cx.listener(|this, event: &MouseDownEvent, _, cx| {
                                                                this.open_dropdown = Some(OpenDropdown {
                                                                    target: DropdownTarget::NewInstanceVersion,
                                                                    position: event.position,
                                                                    width: px(180.0),
                                                                });
                                                                cx.notify();
                                                            }),
                                                        )
                                                        .child(app.modals.new_version.clone())
                                                        .child(svg_icon("icons/chevron-down.svg", px(10.0), theme::muted())),
                                                )
                                                .child(circle_button("ver-next", "icons/chevron-right.svg", false).on_click(
                                                    cx.listener(move |this, _, _, cx| {
                                                        if idx + 1 < versions_next.len() {
                                                            let next = versions_next[idx + 1].clone();
                                                            let bg = background_for(&next, None);
                                                            this.ensure_backdrop(bg, true, cx);
                                                            this.modals.new_version = next;
                                                            cx.notify();
                                                        }
                                                    }),
                                                )),
                                        )
                                        .child(
                                            div()
                                                .id("toggle-snaps")
                                                .px(px(10.0))
                                                .py(px(6.0))
                                                .rounded(theme::radius_pill())
                                                .bg(if app.modals.new_snapshots {
                                                    theme::accent_tint()
                                                } else {
                                                    theme::raised()
                                                })
                                                .border_1()
                                                .border_color(if app.modals.new_snapshots {
                                                    theme::accent_line()
                                                } else {
                                                    theme::edge()
                                                })
                                                .text_size(px(12.0))
                                                .text_color(theme::text())
                                                .cursor_pointer()
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.modals.new_snapshots =
                                                        !this.modals.new_snapshots;
                                                    cx.notify();
                                                }))
                                                .child(tr(locale, "new.snapshots")),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(eyebrow(tr(locale, "new.loader")))
                                .child(segmented_bar().children(loaders.into_iter().map(
                                    |(kind, label)| {
                                        let active = app.modals.new_loader == kind;
                                        segmented_btn(
                                            SharedString::from(format!("nload-{label}")),
                                            label,
                                            active,
                                            cx.listener(move |this, _, _, cx| {
                                                this.modals.new_loader = kind;
                                                cx.notify();
                                            }),
                                        )
                                    },
                                ))),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .pt(px(6.0))
                                .child(
                                    div()
                                        .id("new-browse-packs")
                                        .text_size(px(13.0))
                                        .text_color(theme::muted())
                                        .cursor_pointer()
                                        .hover(|s| s.text_color(theme::text()))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.creating_open = false;
                                            this.view = MainView::Discover;
                                            this.discover.ensure_loaded(this.core.clone(), cx);
                                            cx.notify();
                                        }))
                                        .child(tr(locale, "new.pack")),
                                )
                                .child(
                                    primary_pill(
                                        "new-create-btn",
                                        if app.modals.creating {
                                            tr(locale, "new.creating")
                                        } else {
                                            tr(locale, "new.create")
                                        },
                                        app.modals.creating || app.modals.new_version.is_empty(),
                                    )
                                    .when(!app.modals.creating, |btn| {
                                        btn.on_click(cx.listener(|this, _, _, cx| {
                                            let raw = this.modals.new_name.read(cx).value().trim().to_string();
                                            let ver = this.modals.new_version.clone();
                                            let name = if raw.is_empty() {
                                                format!("Minecraft {ver}")
                                            } else {
                                                raw
                                            };
                                            let loader = this.modals.new_loader;
                                            this.create_instance(name, ver, loader, cx);
                                        }))
                                    }),
                                ),
                        ),
                ),
        )
        .into_any_element()
}

pub fn render_settings_panel(app: &LauncherApp, cx: &mut Context<LauncherApp>) -> AnyElement {
    let locale = app.locale();
    let mem_display = if app.settings.memory_auto {
        format_gb(app.memory_advice.standard)
    } else {
        format_gb(app.settings.memory_mb)
    };

    div()
        .id("settings-backdrop")
        .absolute()
        .inset_0()
        .occlude()
        .pt(px(56.0))
        .pr(px(12.0))
        .pb(px(12.0))
        .flex()
        .justify_end()
        .bg(theme::scrim())
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                let next = this.modals.build_global_settings(&this.settings, cx);
                this.save_settings(next, cx);
                this.settings_open = false;
                cx.notify();
            }),
        )
        .child(
            div()
                .id("settings-card")
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .w(px(440.0))
                .h_full()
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
                        .px(px(26.0))
                        .pt(px(24.0))
                        .pb(px(14.0))
                        .border_b_1()
                        .border_color(theme::edge())
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .font_family(theme::FONT_DISPLAY)
                                        .text_size(px(20.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme::text())
                                        .child(tr(locale, "settings.title")),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(theme::muted())
                                        .child(format!("Vendetta {}", app.app_version)),
                                ),
                        )
                        .child(circle_button("settings-close", "icons/close.svg", false).on_click(cx.listener(
                            |this, _, _, cx| {
                                let next = this.modals.build_global_settings(&this.settings, cx);
                                this.save_settings(next, cx);
                                this.settings_open = false;
                                cx.notify();
                            },
                        ))),
                )
                .child(
                    div()
                        .id("settings-scroll")
                        .flex_1()
                        .overflow_y_scroll()
                        .px(px(26.0))
                        .pt(px(24.0))
                        .pb(px(26.0))
                        .flex()
                        .flex_col()
                        .gap(px(26.0))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(8.0))
                                .child(eyebrow(tr(locale, "settings.sectionGame")))
                                .child(
                                    group_card()
                                        .child(
                                            group_row(false)
                                                .child(div().child(tr(locale, "settings.memory")))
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
                                                        .when(!app.settings.memory_auto, |el| {
                                                            el.child(circle_button("gmem-dec", "icons/chevron-left.svg", false).on_click(
                                                                cx.listener(|this, _, _, cx| {
                                                                    this.settings.memory_mb = this
                                                                        .settings
                                                                        .memory_mb
                                                                        .saturating_sub(512)
                                                                        .max(1024);
                                                                    let next = this
                                                                        .modals
                                                                        .build_global_settings(&this.settings, cx);
                                                                    this.save_settings(next, cx);
                                                                }),
                                                            ))
                                                            .child(circle_button("gmem-inc", "icons/chevron-right.svg", false).on_click(
                                                                cx.listener(|this, _, _, cx| {
                                                                    this.settings.memory_mb = (this
                                                                        .settings
                                                                        .memory_mb
                                                                        + 512)
                                                                        .min(32768);
                                                                    let next = this
                                                                        .modals
                                                                        .build_global_settings(&this.settings, cx);
                                                                    this.save_settings(next, cx);
                                                                }),
                                                            ))
                                                        })
                                                        .child(
                                                            outline_pill(
                                                                "gmem-mode",
                                                                if app.settings.memory_auto {
                                                                    tr(locale, "memory.auto")
                                                                } else {
                                                                    tr(locale, "memory.custom")
                                                                },
                                                                false,
                                                            )
                                                            .on_click(cx.listener(|this, _, _, cx| {
                                                                this.settings.memory_auto =
                                                                    !this.settings.memory_auto;
                                                                let next = this
                                                                    .modals
                                                                    .build_global_settings(&this.settings, cx);
                                                                this.save_settings(next, cx);
                                                            })),
                                                        ),
                                                ),
                                        )
                                        .child(
                                            group_row(true)
                                                .child(div().child(tr(locale, "settings.gameWindow")))
                                                .child(
                                                    div()
                                                        .flex()
                                                        .items_center()
                                                        .gap(px(6.0))
                                                        .child(div().w(px(72.0)).child(app.modals.set_width.clone()))
                                                        .child(div().text_color(theme::muted()).child("×"))
                                                        .child(div().w(px(72.0)).child(app.modals.set_height.clone())),
                                                ),
                                        )
                                        .child(group_row(true).child(checkbox_row(
                                            "chk-console",
                                            tr(locale, "settings.openConsole"),
                                            app.settings.open_console,
                                            cx.listener(|this, _, _, cx| {
                                                this.settings.open_console = !this.settings.open_console;
                                                let next = this.modals.build_global_settings(&this.settings, cx);
                                                this.save_settings(next, cx);
                                            }),
                                        )))
                                        .child(group_row(true).child(checkbox_row(
                                            "chk-min",
                                            tr(locale, "settings.minimize"),
                                            app.settings.minimize_on_launch,
                                            cx.listener(|this, _, _, cx| {
                                                this.settings.minimize_on_launch =
                                                    !this.settings.minimize_on_launch;
                                                let next = this.modals.build_global_settings(&this.settings, cx);
                                                this.save_settings(next, cx);
                                            }),
                                        )))
                                        .child(group_row(true).child(checkbox_row(
                                            "chk-theme",
                                            tr(locale, "settings.gameTheme"),
                                            app.settings.game_theme,
                                            cx.listener(|this, _, _, cx| {
                                                this.settings.game_theme = !this.settings.game_theme;
                                                let next = this.modals.build_global_settings(&this.settings, cx);
                                                this.save_settings(next, cx);
                                            }),
                                        ))),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(8.0))
                                .child(eyebrow("Java"))
                                .child(
                                    group_card()
                                        .child(
                                            group_row_stacked(false)
                                                .child(div().text_size(px(12.5)).text_color(theme::muted()).child(tr(locale, "settings.jvmArgs")))
                                                .child(app.modals.set_jvm_args.clone()),
                                        )
                                        .child(
                                            group_row_stacked(true)
                                                .child(div().text_size(px(12.5)).text_color(theme::muted()).child(tr(locale, "settings.javaPath")))
                                                .child(app.modals.set_java_path.clone()),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(8.0))
                                .child(eyebrow(tr(locale, "settings.sectionLauncher")))
                                .child(
                                    group_card()
                                        .child(
                                            group_row_stacked(false)
                                                .child(div().text_size(px(12.5)).text_color(theme::muted()).child(tr(locale, "settings.clientId")))
                                                .child(app.modals.set_client_id.clone()),
                                        )
                                        .child(
                                            group_row(true)
                                                .child(div().child(tr(locale, "settings.instancesFolder")))
                                                .child(
                                                    outline_pill("open-inst-dir", tr(locale, "settings.open"), false)
                                                        .on_click(cx.listener(|this, _, _, _| {
                                                            if let Some(core) = &this.core {
                                                                let _ = core.open_instances_dir();
                                                            }
                                                        })),
                                                ),
                                        )
                                        .child(
                                            group_row(true)
                                                .child(div().child(tr(locale, "settings.language")))
                                                .child(
                                                    div()
                                                        .id("settings-lang-picker")
                                                        .w(px(150.0))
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
                                                                    target: DropdownTarget::SettingsLanguage,
                                                                    position: event.position,
                                                                    width: px(160.0),
                                                                });
                                                                cx.notify();
                                                            }),
                                                        )
                                                        .child(if app.settings.language == "pl" {
                                                            "Polski"
                                                        } else {
                                                            "English"
                                                        })
                                                        .child(svg_icon("icons/chevron-down.svg", px(12.0), theme::muted())),
                                                ),
                                        ),
                                ),
                        ),
                ),
        )
        .into_any_element()
}

fn lang_btn(
    id: &'static str,
    label: &'static str,
    active: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .px(px(12.0))
        .h(px(28.0))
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
        .text_size(px(12.0))
        .text_color(theme::text())
        .cursor_pointer()
        .on_click(on_click)
        .child(label)
}

pub fn render_setup_wizard(app: &LauncherApp, cx: &mut Context<LauncherApp>) -> AnyElement {
    let locale = app.locale();
    let step = app.modals.setup_step;
    let active_ms = app.active_account().filter(|a| !a.demo);

    div()
        .id("setup-backdrop")
        .absolute()
        .inset_0()
        .bg(theme::bg())
        .flex()
        .items_center()
        .justify_center()
        .p(px(24.0))
        .child(
            div()
                .w(px(480.0))
                .p(px(28.0))
                .rounded(theme::radius_xl())
                .bg(theme::panel_solid())
                .border_1()
                .border_color(theme::edge_strong())
                .flex()
                .flex_col()
                .gap(px(22.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(svg_icon("icons/logo.svg", px(36.0), theme::text()))
                        .child(
                            div()
                                .flex()
                                .gap(px(6.0))
                                .children((0..4).map(|i| {
                                    div()
                                        .w(px(22.0))
                                        .h(px(4.0))
                                        .rounded(theme::radius_pill())
                                        .bg(if i <= step {
                                            theme::accent()
                                        } else {
                                            theme::raised_hover()
                                        })
                                })),
                        ),
                )
                .child(match step {
                    0 => div()
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(
                            div()
                                .font_family(theme::FONT_DISPLAY)
                                .text_size(px(22.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(tr(locale, "setup.welcome")),
                        )
                        .child(
                            div()
                                .text_size(px(14.0))
                                .text_color(theme::muted())
                                .child(tr(locale, "setup.welcomeBody")),
                        )
                        .child(
                            group_card().child(
                                group_row(false)
                                    .child(div().child(tr(locale, "settings.language")))
                                    .child(
                                        div()
                                            .flex()
                                            .gap(px(6.0))
                                            .child(lang_btn(
                                                "setup-en",
                                                "English",
                                                app.settings.language == "en",
                                                cx.listener(|this, _, _, cx| {
                                                    this.settings.language = "en".to_string();
                                                    cx.notify();
                                                }),
                                            ))
                                            .child(lang_btn(
                                                "setup-pl",
                                                "Polski",
                                                app.settings.language == "pl",
                                                cx.listener(|this, _, _, cx| {
                                                    this.settings.language = "pl".to_string();
                                                    cx.notify();
                                                }),
                                            )),
                                    ),
                            ),
                        )
                        .into_any_element(),
                    1 => div()
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(
                            div()
                                .font_family(theme::FONT_DISPLAY)
                                .text_size(px(22.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(tr(locale, "settings.memory")),
                        )
                        .child(
                            div()
                                .text_size(px(14.0))
                                .text_color(theme::muted())
                                .child(tr(locale, "setup.memoryBody")),
                        )
                        .child(
                            group_card().child(
                                group_row(false)
                                    .child(
                                        div()
                                            .font_family(theme::FONT_MONO)
                                            .text_size(px(15.0))
                                            .child(format!(
                                                "{} GB",
                                                format_gb(if app.settings.memory_auto {
                                                    app.memory_advice.standard
                                                } else {
                                                    app.settings.memory_mb
                                                })
                                            )),
                                    )
                                    .child(
                                        outline_pill(
                                            "setup-mem-mode",
                                            if app.settings.memory_auto {
                                                tr(locale, "memory.auto")
                                            } else {
                                                tr(locale, "memory.custom")
                                            },
                                            false,
                                        )
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.settings.memory_auto = !this.settings.memory_auto;
                                            cx.notify();
                                        })),
                                    ),
                            ),
                        )
                        .into_any_element(),
                    2 => div()
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(
                            div()
                                .font_family(theme::FONT_DISPLAY)
                                .text_size(px(22.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(tr(locale, "setup.gameTitle")),
                        )
                        .child(
                            group_card()
                                .child(group_row(false).child(checkbox_row(
                                    "setup-console",
                                    tr(locale, "settings.openConsole"),
                                    app.settings.open_console,
                                    cx.listener(|this, _, _, cx| {
                                        this.settings.open_console = !this.settings.open_console;
                                        cx.notify();
                                    }),
                                )))
                                .child(group_row(true).child(checkbox_row(
                                    "setup-min",
                                    tr(locale, "settings.minimize"),
                                    app.settings.minimize_on_launch,
                                    cx.listener(|this, _, _, cx| {
                                        this.settings.minimize_on_launch =
                                            !this.settings.minimize_on_launch;
                                        cx.notify();
                                    }),
                                )))
                                .child(group_row(true).child(checkbox_row(
                                    "setup-theme",
                                    tr(locale, "settings.gameTheme"),
                                    app.settings.game_theme,
                                    cx.listener(|this, _, _, cx| {
                                        this.settings.game_theme = !this.settings.game_theme;
                                        cx.notify();
                                    }),
                                ))),
                        )
                        .into_any_element(),
                    _ => div()
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(
                            div()
                                .font_family(theme::FONT_DISPLAY)
                                .text_size(px(22.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(tr(locale, "setup.accountTitle")),
                        )
                        .child(
                            div()
                                .text_size(px(14.0))
                                .text_color(theme::muted())
                                .child(tr(locale, "setup.accountBody")),
                        )
                        .child(if let Some(acc) = active_ms {
                            group_card()
                                .child(group_row(false).child(format!("Signed in as {}", acc.name)))
                                .into_any_element()
                        } else {
                            primary_pill("setup-signin", tr(locale, "setup.signIn"), app.signing_in)
                                .when(!app.signing_in, |btn| {
                                    btn.on_click(cx.listener(|this, _, _, cx| {
                                        this.sign_in_microsoft(cx);
                                    }))
                                })
                                .into_any_element()
                        })
                        .into_any_element(),
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .pt(px(6.0))
                        .child(if step > 0 {
                            outline_pill("setup-back", tr(locale, "setup.back"), false)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.modals.setup_step = this.modals.setup_step.saturating_sub(1);
                                    cx.notify();
                                }))
                                .into_any_element()
                        } else {
                            div().into_any_element()
                        })
                        .child(if step < 3 {
                            primary_pill("setup-next", tr(locale, "setup.next"), false)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let next = this.modals.build_global_settings(&this.settings, cx);
                                    this.save_settings(next, cx);
                                    this.modals.setup_step += 1;
                                    cx.notify();
                                }))
                                .into_any_element()
                        } else {
                            primary_pill("setup-finish", tr(locale, "setup.finish"), false)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let next = this.modals.build_global_settings(&this.settings, cx);
                                    this.save_settings(next, cx);
                                    this.complete_setup(cx);
                                }))
                                .into_any_element()
                        }),
                ),
        )
        .into_any_element()
}

pub fn render_duplicate_dialog(app: &LauncherApp, cx: &mut Context<LauncherApp>) -> AnyElement {
    let Some(inst) = app.duplicating.clone() else {
        return div().into_any_element();
    };
    let locale = app.locale();
    let inst_id = inst.id.clone();

    div()
        .id("dup-backdrop")
        .absolute()
        .inset_0()
        .occlude()
        .bg(theme::scrim())
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.duplicating = None;
                cx.notify();
            }),
        )
        .child(
            div()
                .id("dup-card")
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .w(px(380.0))
                .p(px(22.0))
                .rounded(theme::radius_l())
                .bg(theme::panel_solid())
                .border_1()
                .border_color(theme::edge_strong())
                .flex()
                .flex_col()
                .gap(px(14.0))
                .child(
                    div()
                        .font_family(theme::FONT_DISPLAY)
                        .text_size(px(18.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(tr(locale, "copy.title")),
                )
                .child(app.modals.dup_name.clone())
                .child(
                    group_card().children(DUP_PARTS.iter().enumerate().map(|(i, (_, label))| {
                        let checked = app.modals.dup_parts[i];
                        group_row(i > 0).child(checkbox_row(
                            SharedString::from(format!("dup-p-{i}")),
                            *label,
                            checked,
                            cx.listener(move |this, _, _, cx| {
                                this.modals.dup_parts[i] = !this.modals.dup_parts[i];
                                cx.notify();
                            }),
                        ))
                    })),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.0))
                        .child(outline_pill("dup-cancel", tr(locale, "common.cancel"), false).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.duplicating = None;
                                cx.notify();
                            }),
                        ))
                        .child(
                            primary_pill("dup-confirm", tr(locale, "instance.duplicate"), false)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let name = this.modals.dup_name.read(cx).value().trim().to_string();
                                    let parts: Vec<Part> = DUP_PARTS
                                        .iter()
                                        .enumerate()
                                        .filter_map(|(i, (p, _))| this.modals.dup_parts[i].then_some(*p))
                                        .collect();
                                    this.duplicate_instance(inst_id.clone(), name, parts, cx);
                                })),
                        ),
                ),
        )
        .into_any_element()
}

pub fn render_incompatible_dialog(app: &LauncherApp, cx: &mut Context<LauncherApp>) -> AnyElement {
    let Some(prompt) = app.incompatible.as_ref() else {
        return div().into_any_element();
    };
    let locale = app.locale();

    div()
        .id("incompat-backdrop")
        .absolute()
        .inset_0()
        .occlude()
        .bg(theme::scrim())
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.incompatible = None;
                cx.notify();
            }),
        )
        .child(
            div()
                .id("incompat-card")
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .w(px(420.0))
                .p(px(22.0))
                .rounded(theme::radius_l())
                .bg(theme::panel_solid())
                .border_1()
                .border_color(theme::edge_strong())
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    div()
                        .font_family(theme::FONT_DISPLAY)
                        .text_size(px(18.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(tr(locale, "incompatible.title")),
                )
                .child(
                    div()
                        .text_size(px(13.5))
                        .text_color(theme::soft())
                        .child(tr(locale, "incompatible.body")),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .p(px(12.0))
                        .rounded(theme::radius_m())
                        .bg(theme::well())
                        .border_1()
                        .border_color(theme::edge())
                        .children(prompt.names.iter().map(|name| {
                            div()
                                .text_size(px(13.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme::warning())
                                .child(name.clone())
                        })),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.0))
                        .pt(px(4.0))
                        .child(outline_pill("incompat-cancel", tr(locale, "common.cancel"), false).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.incompatible = None;
                                cx.notify();
                            }),
                        ))
                        .child(
                            primary_pill("incompat-confirm", tr(locale, "incompatible.confirm"), false)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.disable_incompatible_and_play(cx);
                                })),
                        ),
                ),
        )
        .into_any_element()
}

pub fn render_notice_line(app: &LauncherApp, cx: &mut Context<LauncherApp>) -> AnyElement {
    let Some(notice) = app.notice.as_ref() else {
        return div().into_any_element();
    };
    div()
        .absolute()
        .bottom(px(20.0))
        .left_0()
        .right_0()
        .flex()
        .justify_center()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .max_w(px(600.0))
                .pl(px(18.0))
                .pr(px(10.0))
                .py(px(10.0))
                .rounded(theme::radius_m())
                .bg(theme::panel_solid())
                .border_1()
                .border_color(theme::edge_strong())
                .child(
                    div()
                        .text_size(px(13.5))
                        .text_color(theme::text())
                        .child(notice.message.clone()),
                )
                .child(circle_button("notice-close", "icons/close.svg", false).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.notice = None;
                        cx.notify();
                    },
                ))),
        )
        .into_any_element()
}

pub fn render_drop_overlay(app: &LauncherApp) -> AnyElement {
    let count = app.dragging_paths.as_ref().map(|p| p.len()).unwrap_or(0);
    div()
        .absolute()
        .inset_0()
        .bg(rgba(0x030000cc))
        .border_2()
        .border_color(theme::accent())
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(10.0))
                .px(px(34.0))
                .py(px(26.0))
                .rounded(theme::radius_xl())
                .bg(theme::panel_solid())
                .border_1()
                .border_color(theme::accent_line())
                .child(
                    div()
                        .font_family(theme::FONT_DISPLAY)
                        .text_size(px(18.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child("Drop to import"),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(theme::muted())
                        .child(format!("{count} file(s)")),
                ),
        )
        .into_any_element()
}
