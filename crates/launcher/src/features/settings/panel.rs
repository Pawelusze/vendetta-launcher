use std::time::{Duration, Instant};

use cobble_core::game::java::DetectedJava;
use cobble_core::links::MICROSOFT_SETUP_URL;
use cobble_core::settings::GlobalSettings;
use gpui::{
    AnyElement, AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Render, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, px, rgba,
};

use crate::features::settings::memory_field::{MemoryChange, MemoryField};
use crate::i18n::format::gigabytes;
use crate::i18n::{Language, tr, tr_fmt};
use crate::state::store::AppStore;
use crate::theme;
use crate::ui::checkbox::checkbox;
use crate::ui::icon::icon;
use crate::ui::label::title;
use crate::ui::section::{row_title, section_group, setting_row, stacked_row};
use crate::ui::segmented::{SegmentedOption, SegmentedStyle, SegmentedTrack, segmented};
use crate::ui::select::{SelectChange, SelectOption, SelectStyle, SelectView};
use crate::ui::text_input::{TextInput, TextInputEvent};

#[derive(Clone, Copy, PartialEq, Eq)]
enum MemMode {
    Auto,
    Custom,
}

pub struct SettingsPanelView {
    memory_auto: bool,
    memory_mb: u32,
    open_console: bool,
    minimize_on_launch: bool,
    game_theme: bool,
    language: String,
    mem_track: SegmentedTrack,
    memory_field: Entity<MemoryField>,
    width_input: Entity<TextInput>,
    height_input: Entity<TextInput>,
    jvm_input: Entity<TextInput>,
    java_input: Entity<TextInput>,
    client_input: Entity<TextInput>,
    lang_select: Entity<SelectView>,
    instances_path: String,
    detected_javas: Vec<DetectedJava>,
    saved_at: Option<Instant>,
}

impl SettingsPanelView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let store = AppStore::of(cx);
        let cur = store.settings.read(cx).current.clone();
        let lang = Language::from_code(&cur.language);
        let instances_path = store.bridge.core.paths.instances().display().to_string();
        let detected_javas = store.bridge.core.detect_javas();

        let memory_field = cx.new(|cx| MemoryField::new(cur.memory_mb, lang, cx));
        let width_str = if cur.game_width > 0 {
            cur.game_width.to_string()
        } else {
            String::new()
        };
        let height_str = if cur.game_height > 0 {
            cur.game_height.to_string()
        } else {
            String::new()
        };
        let width_input = cx.new(|cx| {
            let mut inp = TextInput::new("854", cx);
            inp.max_len = Some(4);
            inp.centered = true;
            inp.set_value(width_str, false, cx);
            inp
        });
        let height_input = cx.new(|cx| {
            let mut inp = TextInput::new("480", cx);
            inp.max_len = Some(4);
            inp.centered = true;
            inp.set_value(height_str, false, cx);
            inp
        });
        let jvm_val = cur.jvm_args.clone();
        let jvm_input = cx.new(|cx| {
            let mut inp = TextInput::new(tr(lang, "settings.jvmPlaceholder"), cx);
            inp.set_value(jvm_val, false, cx);
            inp
        });
        let java_val = cur.java_path.clone();
        let java_input = cx.new(|cx| {
            let mut inp = TextInput::new(tr(lang, "settings.javaPlaceholder"), cx);
            inp.set_value(java_val, false, cx);
            inp
        });
        let client_val = cur.ms_client_id.clone();
        let client_input = cx.new(|cx| {
            let mut inp = TextInput::new(tr(lang, "settings.clientPlaceholder"), cx);
            inp.set_value(client_val, false, cx);
            inp
        });
        let lang_select = cx.new(|cx| {
            SelectView::new(
                "set-lang",
                cur.language.clone(),
                vec![
                    SelectOption::new("pl", "Polski"),
                    SelectOption::new("en", "English"),
                ],
                SelectStyle::default(),
                cx,
            )
        });

        cx.subscribe(&memory_field, |this, _, MemoryChange(mb), cx| {
            this.memory_mb = *mb;
            this.save(cx);
        })
        .detach();
        for inp in [
            &width_input,
            &height_input,
            &jvm_input,
            &java_input,
            &client_input,
        ] {
            cx.subscribe(inp, |this, _, ev, cx| {
                if matches!(ev, TextInputEvent::Submit | TextInputEvent::Blur) {
                    this.save(cx);
                }
            })
            .detach();
        }
        cx.subscribe(&lang_select, |this, _, SelectChange(val), cx| {
            this.language = val.clone();
            this.save(cx);
        })
        .detach();
        cx.observe(&store.settings, |this, _, cx| {
            let lang = AppStore::of(cx).lang(cx);
            this.jvm_input.update(cx, |i, _| {
                i.set_placeholder(tr(lang, "settings.jvmPlaceholder"))
            });
            this.java_input.update(cx, |i, _| {
                i.set_placeholder(tr(lang, "settings.javaPlaceholder"))
            });
            this.client_input.update(cx, |i, _| {
                i.set_placeholder(tr(lang, "settings.clientPlaceholder"))
            });
            cx.notify();
        })
        .detach();

        Self {
            memory_auto: cur.memory_auto,
            memory_mb: cur.memory_mb,
            open_console: cur.open_console,
            minimize_on_launch: cur.minimize_on_launch,
            game_theme: cur.game_theme,
            language: cur.language,
            mem_track: SegmentedTrack::new(),
            memory_field,
            width_input,
            height_input,
            jvm_input,
            java_input,
            client_input,
            lang_select,
            instances_path,
            detected_javas,
            saved_at: None,
        }
    }

    pub fn close_overlays(&mut self, cx: &mut Context<Self>) -> bool {
        self.lang_select.update(cx, |s, cx| s.close(cx))
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let next = GlobalSettings {
            memory_auto: self.memory_auto,
            memory_mb: self.memory_mb,
            jvm_args: self.jvm_input.read(cx).value.clone(),
            java_path: self.java_input.read(cx).value.clone(),
            ms_client_id: self.client_input.read(cx).value.clone(),
            language: self.language.clone(),
            open_console: self.open_console,
            minimize_on_launch: self.minimize_on_launch,
            game_theme: self.game_theme,
            game_width: parse_pixels(&self.width_input.read(cx).value),
            game_height: parse_pixels(&self.height_input.read(cx).value),
        };
        let this_saved = cx.entity().clone();
        AppStore::of(cx).save_settings(
            next,
            Some(Box::new(move |ok, cx| {
                if ok {
                    this_saved.update(cx, |v, cx| {
                        v.saved_at = Some(Instant::now());
                        cx.notify();
                        cx.spawn(async move |this, cx| {
                            cx.background_executor()
                                .timer(Duration::from_millis(2200))
                                .await;
                            let _ = this.update(cx, |v, cx| {
                                if v.saved_at
                                    .is_some_and(|t| t.elapsed() >= Duration::from_millis(2100))
                                {
                                    v.saved_at = None;
                                    cx.notify();
                                }
                            });
                        })
                        .detach();
                    });
                }
            })),
            cx,
        );
    }

    fn set_mem_mode(&mut self, mode: MemMode, cx: &mut Context<Self>) {
        let auto = mode == MemMode::Auto;
        if self.memory_auto == auto {
            return;
        }
        self.memory_auto = auto;
        if !auto {
            self.memory_mb = AppStore::of(cx).settings.read(cx).memory_advice.standard;
        }
        self.save(cx);
        cx.notify();
    }

    fn close(&self, cx: &mut Context<Self>) {
        AppStore::of(cx).ui.update(cx, |u, cx| {
            u.settings_open = false;
            cx.notify();
        });
    }
}

impl Render for SettingsPanelView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let store = AppStore::of(cx);
        let (lang, version, advice) = {
            let s = store.settings.read(cx);
            (s.language(), s.app_version, s.memory_advice)
        };
        let vp = window.viewport_size();
        let vw = f32::from(vp.width);
        let panel_w = 440.0f32.min((vw - 24.0).max(320.0));

        self.memory_field
            .update(cx, |m, cx| m.set_value(self.memory_mb, lang, cx));

        let show_saved = self
            .saved_at
            .is_some_and(|t| t.elapsed() < Duration::from_millis(2200));
        let header = div()
            .w_full()
            .flex_none()
            .pt(px(22.0))
            .px(px(26.0))
            .pb(px(16.0))
            .border_b_1()
            .border_color(theme::edge())
            .flex()
            .items_start()
            .justify_between()
            .gap(px(12.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(title(tr(lang, "settings.title")))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .text_color(theme::muted())
                                    .text_size(px(theme::SIZE_MD))
                                    .child(format!("Vendetta {version}")),
                            )
                            .when(show_saved, |el| {
                                el.child(
                                    div()
                                        .text_color(theme::soft())
                                        .text_size(px(theme::SIZE_MD))
                                        .child(format!("· {}", tr(lang, "settings.saved"))),
                                )
                            }),
                    ),
            )
            .child(
                div()
                    .id("settings-close")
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
                    .on_click(cx.listener(|this, _, _, cx| this.close(cx)))
                    .child(icon("icons/close.svg", px(12.0))),
            );

        let this_mem = cx.entity().clone();
        let mem_seg = segmented(
            "set-mem-mode",
            self.mem_track.clone(),
            if self.memory_auto {
                MemMode::Auto
            } else {
                MemMode::Custom
            },
            vec![
                SegmentedOption {
                    value: MemMode::Auto,
                    label: tr(lang, "memory.auto").into(),
                },
                SegmentedOption {
                    value: MemMode::Custom,
                    label: tr(lang, "memory.custom").into(),
                },
            ],
            SegmentedStyle {
                small: true,
                plain: false,
                compact_tabs: false,
            },
            move |mode, _, cx| {
                this_mem.update(cx, |v, cx| v.set_mem_mode(mode, cx));
            },
        );

        let mut game_rows: Vec<AnyElement> = vec![
            setting_row(false)
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(row_title(tr(lang, "settings.memory")))
                        .when(self.memory_auto, |el| {
                            el.child(
                                div()
                                    .text_color(theme::muted())
                                    .text_size(px(theme::SIZE_SM))
                                    .child(tr_fmt(
                                        lang,
                                        "settings.memoryPacks",
                                        &[("value", &gigabytes(lang, advice.modpack as f64))],
                                    )),
                            )
                        }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .when(self.memory_auto, |el| {
                            el.child(
                                div()
                                    .text_size(px(theme::SIZE_XL))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::text())
                                    .child(format!(
                                        "{} GB",
                                        gigabytes(lang, advice.standard as f64)
                                    )),
                            )
                        })
                        .child(mem_seg),
                )
                .into_any_element(),
        ];

        if !self.memory_auto {
            game_rows.push(stacked_row(
                true,
                None,
                self.memory_field.clone().into_any_element(),
            ));
        }

        game_rows.push(
            setting_row(true)
                .justify_between()
                .gap(px(12.0))
                .child(row_title(tr(lang, "settings.gameWindow")))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .text_color(theme::muted())
                        .child(div().w(px(92.0)).child(self.width_input.clone()))
                        .child("×")
                        .child(div().w(px(92.0)).child(self.height_input.clone())),
                )
                .into_any_element(),
        );

        for (id, key, checked, field) in [
            (
                "set-open-console",
                "settings.openConsole",
                self.open_console,
                (|v| &mut v.open_console) as fn(&mut Self) -> &mut bool,
            ),
            (
                "set-minimize",
                "settings.minimize",
                self.minimize_on_launch,
                |v| &mut v.minimize_on_launch,
            ),
            (
                "set-game-theme",
                "settings.gameTheme",
                self.game_theme,
                |v| &mut v.game_theme,
            ),
        ] {
            let this = cx.entity();
            let toggle = checkbox(id, checked, tr(lang, key), move |_, cx| {
                this.update(cx, |v, cx| {
                    let value = field(v);
                    *value = !*value;
                    v.save(cx);
                    cx.notify();
                });
            });
            game_rows.push(setting_row(true).child(toggle).into_any_element());
        }

        let current_java = self.java_input.read(cx).value.trim().to_owned();
        let detected = self
            .detected_javas
            .iter()
            .take(6)
            .map(|jvm| (jvm.path.display().to_string(), jvm.label.clone()));
        let java_chips = std::iter::once((String::new(), tr(lang, "settings.javaAuto").to_owned()))
            .chain(detected)
            .enumerate()
            .map(|(idx, (path, label))| {
                let active = current_java == path;
                java_chip(idx, label, active).on_click(cx.listener(move |v, _, _, cx| {
                    let path = path.clone();
                    v.java_input
                        .update(cx, |input, cx| input.set_value(path, false, cx));
                    v.save(cx);
                }))
            })
            .collect::<Vec<_>>();
        let java_chips = div()
            .flex()
            .flex_wrap()
            .gap(px(6.0))
            .pt(px(2.0))
            .children(java_chips);

        let java_path_block = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(self.java_input.clone())
            .when(!self.detected_javas.is_empty(), |el| el.child(java_chips))
            .into_any_element();

        let java_rows = vec![
            stacked_row(
                false,
                Some(row_title(tr(lang, "settings.jvmArgs")).into_any_element()),
                self.jvm_input.clone().into_any_element(),
            ),
            stacked_row(
                true,
                Some(row_title(tr(lang, "settings.javaPath")).into_any_element()),
                java_path_block,
            ),
        ];

        let dir_path = store.bridge.core.paths.instances();
        let launcher_rows = vec![
            stacked_row(
                false,
                Some(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(row_title(tr(lang, "settings.clientId")))
                        .child(link_btn(
                            "set-ms-howto",
                            tr(lang, "settings.howTo"),
                            |_, cx| {
                                cx.open_url(MICROSOFT_SETUP_URL);
                            },
                        ))
                        .into_any_element(),
                ),
                self.client_input.clone().into_any_element(),
            ),
            stacked_row(
                true,
                Some(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(row_title(tr(lang, "settings.instancesFolder")))
                        .child(link_btn(
                            "set-open-dir",
                            tr(lang, "settings.open"),
                            move |_, cx| {
                                cx.open_with_system(&dir_path);
                            },
                        ))
                        .into_any_element(),
                ),
                div()
                    .font_family(theme::FONT_MONO)
                    .text_size(px(theme::SIZE_XS))
                    .line_height(px(theme::SIZE_XS * 1.5))
                    .text_color(theme::text())
                    .child(self.instances_path.clone())
                    .into_any_element(),
            ),
            setting_row(true)
                .justify_between()
                .gap(px(16.0))
                .child(row_title(tr(lang, "settings.language")))
                .child(div().w(px(140.0)).child(self.lang_select.clone()))
                .into_any_element(),
            setting_row(true)
                .justify_between()
                .gap(px(16.0))
                .child(row_title(tr(lang, "settings.version")))
                .child(
                    div()
                        .text_color(theme::muted())
                        .text_size(px(theme::SIZE_MD))
                        .child(format!("Vendetta {version}")),
                )
                .into_any_element(),
        ];

        let panel_inner = div()
            .id("settings-panel")
            .w(px(panel_w))
            .h_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(theme::r_xl())
            .bg(rgba(0x0d0d0ff7))
            .border_1()
            .border_color(theme::edge_strong())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .child(header)
            .child(
                div()
                    .id("settings-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(26.0))
                    .pt(px(20.0))
                    .pb(px(26.0))
                    .flex()
                    .flex_col()
                    .gap(px(24.0))
                    .child(section_group(tr(lang, "settings.sectionGame"), game_rows))
                    .child(section_group("Java", java_rows))
                    .child(section_group(
                        tr(lang, "settings.sectionLauncher"),
                        launcher_rows,
                    )),
            );

        div()
            .id("settings-backdrop")
            .absolute()
            .inset_0()
            .pt(px(theme::NAVBAR_HEIGHT))
            .pr(px(12.0))
            .pb(px(12.0))
            .pl(px(12.0))
            .occlude()
            .flex()
            .justify_end()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.close(cx);
                }),
            )
            .child(panel_inner)
            .into_any_element()
    }
}

fn java_chip(idx: usize, label: String, active: bool) -> gpui::Stateful<gpui::Div> {
    let (bg, border, text) = if active {
        (theme::accent_tint(), theme::accent(), theme::text())
    } else {
        (theme::well(), theme::edge(), theme::soft())
    };
    div()
        .id(("java-chip", idx))
        .px(px(9.0))
        .py(px(4.0))
        .rounded(theme::r_pill())
        .bg(bg)
        .border_1()
        .border_color(border)
        .text_color(text)
        .text_size(px(theme::SIZE_XS))
        .font_weight(FontWeight::MEDIUM)
        .hover(|s| {
            s.border_color(theme::edge_strong())
                .text_color(theme::text())
        })
        .child(label)
}

fn link_btn(
    id: &'static str,
    label: &str,
    on_click: impl Fn(&mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme::text())
        .underline()
        .on_click(move |_, window, cx| on_click(window, cx))
        .child(label.to_owned())
        .into_any_element()
}

pub fn parse_pixels(raw: &str) -> u32 {
    raw.trim().parse::<u32>().unwrap_or(0)
}
