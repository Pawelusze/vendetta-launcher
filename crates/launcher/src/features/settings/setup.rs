use std::time::Instant;

use cobble_core::settings::GlobalSettings;
use gpui::{
    AnyElement, AppContext, Bounds, Context, Entity, FontWeight, InteractiveElement, IntoElement,
    MouseButton, ObjectFit, ParentElement, PathBuilder, Pixels, Render, StatefulInteractiveElement,
    Styled, StyledImage, Window, canvas, div, img, linear_color_stop, linear_gradient, point,
    prelude::FluentBuilder, px, rgba,
};

use crate::anim;
use crate::features::settings::memory_field::{MemoryChange, MemoryField};
use crate::features::settings::panel::parse_pixels;
use crate::features::shell::window_controls::{drag_area, resize_edges, window_controls};
use crate::i18n::format::gigabytes;
use crate::i18n::{Language, tr, tr_fmt};
use crate::render::textures::{cached_background_banner, load_background_banner};
use crate::state::store::AppStore;
use crate::theme;
use crate::ui::button::Button;
use crate::ui::checkbox::checkbox;
use crate::ui::icon::icon;
use crate::ui::label::title;
use crate::ui::section::{row_title, setting_row};
use crate::ui::segmented::{SegmentedOption, SegmentedStyle, SegmentedTrack, segmented};
use crate::ui::text_input::TextInput;

const STEPS: [&str; 4] = [
    "settings.language",
    "settings.memory",
    "setup.gameTitle",
    "setup.accountTitle",
];
const ART: &str = "deep-freeze";

#[derive(Clone, Copy, PartialEq, Eq)]
enum LangOpt {
    Pl,
    En,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MemMode {
    Auto,
    Custom,
}

pub struct SetupView {
    step: usize,
    saving: bool,
    language: LangOpt,
    memory_auto: bool,
    memory_mb: u32,
    open_console: bool,
    minimize_on_launch: bool,
    game_theme: bool,
    lang_track: SegmentedTrack,
    mem_track: SegmentedTrack,
    memory_field: Entity<MemoryField>,
    width_input: Entity<TextInput>,
    height_input: Entity<TextInput>,
    opened_at: Instant,
}

impl SetupView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let store = AppStore::of(cx);
        if cached_background_banner(ART).is_none() {
            let rt = store.bridge.runtime.clone();
            cx.spawn(async move |this, cx| {
                let _ = rt.spawn_blocking(|| load_background_banner(ART)).await;
                let _ = this.update(cx, |_, cx| cx.notify());
            })
            .detach();
        }
        let cur = store.settings.read(cx).current.clone();
        let lang = Language::from_code(&cur.language);
        let language = if lang == Language::En {
            LangOpt::En
        } else {
            LangOpt::Pl
        };
        let memory_field = cx.new(|cx| MemoryField::new(cur.memory_mb, lang, cx));
        cx.subscribe(&memory_field, |this, _, MemoryChange(mb), cx| {
            this.memory_mb = *mb;
            cx.notify();
        })
        .detach();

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
            inp.custom_height = Some(32.0);
            inp.set_value(width_str, false, cx);
            inp
        });
        let height_input = cx.new(|cx| {
            let mut inp = TextInput::new("480", cx);
            inp.max_len = Some(4);
            inp.centered = true;
            inp.custom_height = Some(32.0);
            inp.set_value(height_str, false, cx);
            inp
        });

        cx.observe(&store.accounts, |_, _, cx| cx.notify()).detach();
        cx.observe(&store.settings, |_, _, cx| cx.notify()).detach();

        Self {
            step: 0,
            saving: false,
            language,
            memory_auto: cur.memory_auto,
            memory_mb: if cur.memory_auto {
                store.settings.read(cx).memory_advice.standard
            } else {
                cur.memory_mb
            },
            open_console: cur.open_console,
            minimize_on_launch: cur.minimize_on_launch,
            game_theme: cur.game_theme,
            lang_track: SegmentedTrack::new(),
            mem_track: SegmentedTrack::new(),
            memory_field,
            width_input,
            height_input,
            opened_at: Instant::now(),
        }
    }

    fn build_settings(&self, cx: &Context<Self>) -> GlobalSettings {
        let cur = &AppStore::of(cx).settings.read(cx).current;
        GlobalSettings {
            memory_auto: self.memory_auto,
            memory_mb: self.memory_mb,
            jvm_args: cur.jvm_args.clone(),
            java_path: cur.java_path.clone(),
            ms_client_id: cur.ms_client_id.clone(),
            language: match self.language {
                LangOpt::Pl => "pl".to_owned(),
                LangOpt::En => "en".to_owned(),
            },
            open_console: self.open_console,
            minimize_on_launch: self.minimize_on_launch,
            game_theme: self.game_theme,
            game_width: parse_pixels(&self.width_input.read(cx).value),
            game_height: parse_pixels(&self.height_input.read(cx).value),
        }
    }

    fn advance(&mut self, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        self.saving = true;
        cx.notify();
        let next = self.build_settings(cx);
        let view = cx.weak_entity();
        AppStore::of(cx).save_settings(
            next,
            Some(Box::new(move |ok, cx| {
                // The callback runs inside SettingsState::update. Release its borrow first.
                cx.defer(move |cx| {
                    let _ = view.update(cx, |v, cx| {
                        if ok && v.step + 1 == STEPS.len() {
                            let weak = cx.weak_entity();
                            AppStore::of(cx).settings.update(cx, |s, cx| {
                                s.complete_setup(
                                    Some(Box::new(move |_, cx| {
                                        let _ = weak.update(cx, |v, cx| {
                                            v.saving = false;
                                            cx.notify();
                                        });
                                    })),
                                    cx,
                                );
                            });
                        } else {
                            v.saving = false;
                            if ok {
                                v.step += 1;
                            }
                            cx.notify();
                        }
                    });
                });
            })),
            cx,
        );
    }
}

impl Render for SetupView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = match self.language {
            LangOpt::Pl => Language::Pl,
            LangOpt::En => Language::En,
        };
        let store = AppStore::of(cx);
        let advice = store.settings.read(cx).memory_advice;
        self.memory_field
            .update(cx, |m, cx| m.set_value(self.memory_mb, lang, cx));

        let acc_state = store.accounts.read(cx);
        let ms_account = acc_state.active().filter(|a| !a.demo).cloned();
        let signing_in = acc_state.signing_in;

        let opacity = if anim::reduced_motion() {
            1.0
        } else {
            let p = (self.opened_at.elapsed().as_secs_f32() * 1000.0 / 220.0).clamp(0.0, 1.0);
            if p < 1.0 && window.is_window_active() {
                window.request_animation_frame();
            }
            anim::EASE_OUT.eval(p)
        };

        let sidebar = div()
            .relative()
            .flex_none()
            .w(px(258.))
            .h_full()
            .bg(rgba(0x17181eff))
            .when_some(cached_background_banner(ART), |el, art| {
                el.child(
                    div()
                        .absolute()
                        .bottom_0()
                        .left_0()
                        .right_0()
                        .h(px(208.))
                        .overflow_hidden()
                        .child(img(art).size_full().object_fit(ObjectFit::Cover))
                        .child(div().absolute().inset_0().bg(linear_gradient(
                            180.,
                            linear_color_stop(rgba(0x17181eff), 0.),
                            linear_color_stop(rgba(0x17181e20), 1.),
                        ))),
                )
            })
            .child(
                div()
                    .relative()
                    .p(px(28.))
                    .flex()
                    .flex_col()
                    .gap(px(32.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .font_family(theme::FONT_DISPLAY)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(18.))
                            .child(vendetta_logo())
                            .child("Vendetta"),
                    )
                    .child(div().flex().flex_col().gap(px(18.)).children(
                        STEPS.iter().enumerate().map(|(i, key)| {
                            let active = self.step == i;
                            let done = self.step > i;
                            div()
                                .id(("setup-step", i))
                                .flex()
                                .items_center()
                                .gap(px(12.))
                                .text_color(if active {
                                    theme::text()
                                } else {
                                    theme::muted()
                                })
                                .font_weight(if active {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::MEDIUM
                                })
                                .when(done && !self.saving, |el| {
                                    el.cursor_pointer()
                                        .hover(|s| s.text_color(theme::text()))
                                        .on_click(cx.listener(move |v, _, _, cx| {
                                            if !v.saving {
                                                v.step = i;
                                                cx.notify();
                                            }
                                        }))
                                })
                                .child(
                                    div()
                                        .size(px(28.))
                                        .rounded_full()
                                        .border_1()
                                        .border_color(if active {
                                            theme::text()
                                        } else {
                                            theme::edge_strong()
                                        })
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_size(px(12.))
                                        .when(active, |el| {
                                            el.bg(theme::text()).text_color(theme::bg())
                                        })
                                        .when(done, |el| el.child(icon("icons/check.svg", px(14.))))
                                        .when(!done, |el| el.child((i + 1).to_string())),
                                )
                                .child(tr(lang, key))
                        }),
                    )),
            );

        let body: AnyElement = match self.step {
            0 => {
                let this_l = cx.entity().clone();
                let seg = segmented(
                    "setup-lang",
                    self.lang_track.clone(),
                    self.language,
                    vec![
                        SegmentedOption {
                            value: LangOpt::Pl,
                            label: "Polski".into(),
                        },
                        SegmentedOption {
                            value: LangOpt::En,
                            label: "English".into(),
                        },
                    ],
                    SegmentedStyle {
                        small: true,
                        plain: false,
                        compact_tabs: false,
                    },
                    move |opt, _, cx| {
                        this_l.update(cx, |v, cx| {
                            v.language = opt;
                            let code = if opt == LangOpt::En { "en" } else { "pl" };
                            AppStore::of(cx)
                                .settings
                                .update(cx, |s, cx| s.set_language_preview(code, cx));
                            cx.notify();
                        });
                    },
                );
                step_section(
                    tr(lang, "setup.welcome"),
                    Some(tr(lang, "setup.welcomeBody")),
                    group_card(vec![
                        setting_row(false)
                            .justify_between()
                            .gap(px(16.0))
                            .child(row_title(tr(lang, "settings.language")))
                            .child(seg)
                            .into_any_element(),
                    ]),
                )
            }
            1 => {
                let this_m = cx.entity().clone();
                let seg = segmented(
                    "setup-mem",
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
                        this_m.update(cx, |v, cx| {
                            v.memory_auto = mode == MemMode::Auto;
                            cx.notify();
                        });
                    },
                );
                let std_gb = gigabytes(lang, advice.standard as f64);
                let mp_gb = gigabytes(lang, advice.modpack as f64);
                let cur_gb = if self.memory_auto {
                    std_gb.clone()
                } else {
                    gigabytes(lang, self.memory_mb as f64)
                };
                let mut rows = vec![
                    setting_row(false)
                        .justify_between()
                        .gap(px(12.0))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(theme::text())
                                        .child(format!("{cur_gb} GB")),
                                )
                                .when(self.memory_auto, |el| {
                                    el.child(
                                        div()
                                            .text_color(theme::muted())
                                            .text_size(px(theme::SIZE_SM))
                                            .child(tr_fmt(
                                                lang,
                                                "setup.memoryAuto",
                                                &[("standard", &std_gb), ("modpack", &mp_gb)],
                                            )),
                                    )
                                }),
                        )
                        .child(seg)
                        .into_any_element(),
                ];
                if !self.memory_auto {
                    rows.push(
                        div()
                            .w_full()
                            .px(px(16.0))
                            .pt(px(12.0))
                            .pb(px(14.0))
                            .border_t_1()
                            .border_color(theme::edge())
                            .child(self.memory_field.clone())
                            .into_any_element(),
                    );
                }
                step_section(
                    tr(lang, "settings.memory"),
                    Some(tr(lang, "setup.memoryBody")),
                    group_card(rows),
                )
            }
            2 => {
                let t1 = cx.entity().clone();
                let t2 = cx.entity().clone();
                let t3 = cx.entity().clone();
                let rows = vec![
                    setting_row(false)
                        .justify_between()
                        .gap(px(12.0))
                        .child(row_title(tr(lang, "settings.gameWindow")))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .text_color(theme::muted())
                                .child(div().w(px(72.0)).child(self.width_input.clone()))
                                .child("×")
                                .child(div().w(px(72.0)).child(self.height_input.clone())),
                        )
                        .into_any_element(),
                    checkbox_row(checkbox(
                        "setup-console",
                        self.open_console,
                        tr(lang, "settings.openConsole"),
                        move |_, cx| {
                            t1.update(cx, |v, cx| {
                                v.open_console = !v.open_console;
                                cx.notify();
                            });
                        },
                    )),
                    checkbox_row(checkbox(
                        "setup-min",
                        self.minimize_on_launch,
                        tr(lang, "settings.minimize"),
                        move |_, cx| {
                            t2.update(cx, |v, cx| {
                                v.minimize_on_launch = !v.minimize_on_launch;
                                cx.notify();
                            });
                        },
                    )),
                    checkbox_row(checkbox(
                        "setup-theme",
                        self.game_theme,
                        tr(lang, "settings.gameTheme"),
                        move |_, cx| {
                            t3.update(cx, |v, cx| {
                                v.game_theme = !v.game_theme;
                                cx.notify();
                            });
                        },
                    )),
                ];
                step_section(tr(lang, "setup.gameTitle"), None, group_card(rows))
            }
            _ => {
                let inner: AnyElement = if let Some(ref acc) = ms_account {
                    group_card(vec![
                        setting_row(false)
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme::text())
                            .child(tr_fmt(lang, "setup.signedIn", &[("name", &acc.name)]))
                            .into_any_element(),
                    ])
                } else {
                    div()
                        .flex()
                        .child(
                            Button::primary(
                                "setup-signin",
                                tr(
                                    lang,
                                    if signing_in {
                                        "profile.finish"
                                    } else {
                                        "setup.signIn"
                                    },
                                ),
                            )
                            .disabled(signing_in || self.saving)
                            .on_click(move |_, cx| {
                                AppStore::of(cx)
                                    .accounts
                                    .update(cx, |accounts, cx| accounts.sign_in(cx));
                            }),
                        )
                        .into_any_element()
                };
                step_section(
                    tr(lang, "setup.accountTitle"),
                    ms_account.is_none().then(|| tr(lang, "setup.accountBody")),
                    inner,
                )
            }
        };

        let advance = cx.entity();
        let last = self.step + 1 == STEPS.len();
        let footer = div()
            .w_full()
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .child(if self.step > 0 {
                plain_btn(
                    "setup-back",
                    tr(lang, "setup.back"),
                    self.saving,
                    cx.listener(|v, _, _, cx| {
                        v.step = v.step.saturating_sub(1);
                        cx.notify();
                    }),
                )
            } else {
                div().into_any_element()
            })
            .child(if last && ms_account.is_none() {
                plain_btn(
                    "setup-skip",
                    tr(lang, "setup.skip"),
                    self.saving,
                    move |_, _, cx| advance.update(cx, |v, cx| v.advance(cx)),
                )
            } else {
                Button::primary(
                    "setup-next",
                    tr(lang, if last { "setup.finish" } else { "setup.next" }),
                )
                .disabled(self.saving)
                .on_click(move |_, cx| advance.update(cx, |v, cx| v.advance(cx)))
                .into_any_element()
            });

        div()
            .id("setup-backdrop")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme::bg())
            .opacity(opacity)
            .on_mouse_down(MouseButton::Left, |ev, window, _| {
                if ev.click_count == 1 {
                    window.start_window_move();
                }
            })
            .child(
                drag_area()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(theme::NAVBAR_HEIGHT))
                    .px(px(22.0))
                    .flex()
                    .items_center()
                    .justify_end()
                    .children(window_controls(window)),
            )
            .children(resize_edges(window))
            .child(
                div()
                    .w(px(810.))
                    .h(px(458.))
                    .rounded(theme::r_xl())
                    .overflow_hidden()
                    .bg(rgba(0x0e0e11ff))
                    .border_1()
                    .border_color(theme::edge())
                    .flex()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(sidebar)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .flex()
                            .flex_col()
                            .px(px(40.))
                            .pt(px(48.))
                            .pb(px(32.))
                            .child(
                                div()
                                    .id(("setup-body", self.step))
                                    .flex_1()
                                    .min_h_0()
                                    .overflow_y_scroll()
                                    .child(body),
                            )
                            .child(footer),
                    ),
            )
            .into_any_element()
    }
}

fn step_section(heading: &str, body: Option<&str>, content: AnyElement) -> AnyElement {
    div()
        .w_full()
        .pb(px(18.))
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(title(heading.to_owned()))
        .when_some(body, |el, b| {
            el.child(
                div()
                    .text_color(theme::muted())
                    .line_height(px(theme::SIZE_BASE * 1.45))
                    .child(b.to_owned()),
            )
        })
        .child(div().mt(px(12.)).child(content))
        .into_any_element()
}

fn group_card(rows: Vec<AnyElement>) -> AnyElement {
    div()
        .w_full()
        .flex()
        .flex_col()
        .rounded(theme::r_l())
        .bg(theme::raised())
        .border_1()
        .border_color(theme::edge())
        .children(rows)
        .into_any_element()
}

fn checkbox_row(toggle: AnyElement) -> AnyElement {
    setting_row(true).child(toggle).into_any_element()
}

fn plain_btn(
    id: &'static str,
    label: &str,
    disabled: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let mut el = div()
        .id(id)
        .h(px(40.0))
        .px(px(12.0))
        .flex()
        .items_center()
        .font_weight(FontWeight::MEDIUM)
        .text_color(if disabled {
            theme::faint()
        } else {
            theme::muted()
        })
        .when(!disabled, |d| d.hover(|s| s.text_color(theme::text())))
        .child(label.to_owned());
    if !disabled {
        el = el.on_click(on_click);
    }
    el.into_any_element()
}

fn vendetta_logo() -> AnyElement {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, _, window, _| {
            let ox = f32::from(bounds.origin.x);
            let oy = f32::from(bounds.origin.y);
            let s = f32::from(bounds.size.width) / 64.0;
            let stroke = px(2.4 * s);
            let pt = |x: f32, y: f32| point(px(ox + x * s), px(oy + y * s));
            let text = theme::text();

            let faces: [(&[(f32, f32)], f32); 3] = [
                (
                    &[(32.0, 10.9), (48.6, 20.5), (32.0, 30.1), (15.4, 20.5)],
                    0.20,
                ),
                (
                    &[
                        (30.45, 32.95),
                        (13.85, 23.35),
                        (13.85, 42.55),
                        (30.45, 52.15),
                    ],
                    0.10,
                ),
                (
                    &[
                        (35.15, 33.85),
                        (35.15, 47.95),
                        (47.35, 40.85),
                        (47.35, 26.75),
                    ],
                    1.0,
                ),
            ];
            for (pts, fill_alpha) in faces {
                let mut f = PathBuilder::fill();
                let mut st = PathBuilder::stroke(stroke);
                for (i, &(x, y)) in pts.iter().enumerate() {
                    if i == 0 {
                        f.move_to(pt(x, y));
                        st.move_to(pt(x, y));
                    } else {
                        f.line_to(pt(x, y));
                        st.line_to(pt(x, y));
                    }
                }
                f.close();
                st.close();
                if let Ok(p) = f.build() {
                    window.paint_path(p, text.opacity(fill_alpha));
                }
                if let Ok(p) = st.build() {
                    window.paint_path(p, text);
                }
            }
        },
    )
    .size(px(38.0))
    .flex_none()
    .into_any_element()
}
