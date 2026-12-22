use std::time::Instant;

use cobble_core::game::diagnose::CrashCause;
use cobble_core::settings::GlobalSettings;
use gpui::{
    ClipboardItem, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px, rgba,
};

use crate::i18n::format::gigabytes;
use crate::i18n::{tr, tr_fmt};
use crate::state::store::AppStore;
use crate::theme;
use crate::ui::button::Button;
use crate::ui::modal::{modal_backdrop, modal_card, modal_fade_alpha};

pub struct CrashDialogView {
    opened_at: Instant,
}

impl CrashDialogView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let store = AppStore::of(cx);
        cx.observe(&store.ui, |_, _, cx| cx.notify()).detach();
        cx.observe(&store.settings, |_, _, cx| cx.notify()).detach();
        Self {
            opened_at: Instant::now(),
        }
    }

    fn dismiss(&mut self, cx: &mut Context<Self>) {
        AppStore::of(cx).ui.update(cx, |u, cx| {
            u.crash = None;
            cx.notify();
        });
    }

    fn open_console(&mut self, instance_id: String, cx: &mut Context<Self>) {
        self.dismiss(cx);
        AppStore::of(cx).open_console_errors(instance_id, cx);
    }

    fn relaunch(&mut self, instance_id: String, cx: &mut Context<Self>) {
        self.dismiss(cx);
        AppStore::of(cx)
            .instances
            .update(cx, |insts, cx| insts.play(instance_id, cx));
    }

    fn bump_memory_and_relaunch(
        &mut self,
        instance_id: String,
        next_mb: u32,
        cx: &mut Context<Self>,
    ) {
        self.dismiss(cx);
        let id_play = instance_id.clone();
        AppStore::of(cx).instances.update(cx, |insts, cx| {
            insts.set_memory(instance_id, Some(next_mb), cx);
            insts.play(id_play, cx);
        });
    }

    fn use_auto_java_and_relaunch(&mut self, instance_id: String, cx: &mut Context<Self>) {
        let s = AppStore::of(cx);
        let cur = s.settings.read(cx).current.clone();
        self.dismiss(cx);
        let next = GlobalSettings {
            memory_auto: cur.memory_auto,
            memory_mb: cur.memory_mb,
            jvm_args: cur.jvm_args,
            java_path: String::new(),
            ms_client_id: cur.ms_client_id,
            language: cur.language,
            open_console: cur.open_console,
            minimize_on_launch: cur.minimize_on_launch,
            game_theme: cur.game_theme,
            game_width: cur.game_width,
            game_height: cur.game_height,
        };
        s.save_settings(
            next,
            Some(Box::new(move |ok, cx| {
                if ok {
                    AppStore::of(cx)
                        .instances
                        .update(cx, |insts, cx| insts.play(instance_id, cx));
                }
            })),
            cx,
        );
    }
}

impl Render for CrashDialogView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let store = AppStore::of(cx);
        let Some(report) = store.ui.read(cx).crash.clone() else {
            return div().into_any_element();
        };

        let lang = store.lang(cx);
        let overlay_alpha = modal_fade_alpha(self.opened_at, window);

        let (current_mb, max_mb) = {
            let s = store.settings.read(cx);
            let cur = store
                .instances
                .read(cx)
                .list
                .iter()
                .find(|i| i.id == report.instance_id)
                .map(|i| s.memory_for(i))
                .unwrap_or(s.current.memory_mb);
            let max = (s.memory_advice.modpack.saturating_mul(2)).clamp(8192, 16384);
            (cur, max)
        };
        let next_mb = (current_mb + 2048).min(max_mb.max(current_mb + 1024));
        let has_custom_java = !store.settings.read(cx).current.java_path.trim().is_empty();

        let (title_text, body_text) = match &report.diagnosis.cause {
            CrashCause::OutOfMemory => (
                tr(lang, "crash.oomTitle").to_owned(),
                tr_fmt(
                    lang,
                    "crash.oomBody",
                    &[
                        ("current", &gigabytes(lang, f64::from(current_mb))),
                        ("next", &gigabytes(lang, f64::from(next_mb))),
                    ],
                ),
            ),
            CrashCause::WrongJava { required } => {
                let body = match required {
                    Some(ver) => tr_fmt(lang, "crash.javaBody", &[("ver", &ver.to_string())]),
                    None => tr(lang, "crash.javaBodyGeneric").to_owned(),
                };
                (tr(lang, "crash.javaTitle").to_owned(), body)
            }
            CrashCause::GraphicsDriver => (
                tr(lang, "crash.gpuTitle").to_owned(),
                tr(lang, "crash.gpuBody").to_owned(),
            ),
            CrashCause::Generic | CrashCause::IncompatibleMods(_) => (
                tr(lang, "crash.title").to_owned(),
                tr_fmt(
                    lang,
                    "crash.genericBody",
                    &[("code", &report.diagnosis.exit_code.to_string())],
                ),
            ),
        };

        let vw = f32::from(window.viewport_size().width);
        let card_w = 500.0_f32.min((vw - 32.0).max(300.0));

        let tail_text = report.diagnosis.tail.join("\n");
        let full_report = format!(
            "Vendetta crash report — {} (exit code {})\n{}\n",
            report.instance_name, report.diagnosis.exit_code, tail_text
        );

        let mut snippet = div()
            .id("crash-tail")
            .max_h(px(160.0))
            .overflow_y_scroll()
            .px(px(12.0))
            .py(px(10.0))
            .rounded(theme::r_m())
            .bg(theme::well())
            .border_1()
            .border_color(theme::edge())
            .font_family(theme::FONT_MONO)
            .text_size(px(theme::SIZE_SM))
            .line_height(px(theme::SIZE_SM * 1.45))
            .flex()
            .flex_col()
            .gap(px(3.0));
        for line in &report.diagnosis.tail {
            let color = if line.contains("/ERROR]")
                || line.contains("Exception")
                || line.contains("OutOfMemoryError")
            {
                theme::danger()
            } else {
                theme::soft()
            };
            snippet = snippet.child(div().text_color(color).child(line.clone()));
        }

        let this_console = cx.entity().clone();
        let id_console = report.instance_id.clone();
        let notices_copy = store.notices;
        let this_primary = cx.entity().clone();
        let id_primary = report.instance_id.clone();

        let primary_btn = match &report.diagnosis.cause {
            CrashCause::OutOfMemory if next_mb > current_mb => {
                let lbl = tr_fmt(
                    lang,
                    "crash.oomFix",
                    &[("next", &gigabytes(lang, f64::from(next_mb)))],
                );
                Button::primary("crash-fix-oom", lbl).on_click(move |_, cx| {
                    this_primary.update(cx, |v, cx| {
                        v.bump_memory_and_relaunch(id_primary.clone(), next_mb, cx);
                    });
                })
            }
            CrashCause::WrongJava { .. } if has_custom_java => {
                Button::primary("crash-fix-java", tr(lang, "crash.javaFix")).on_click(
                    move |_, cx| {
                        this_primary.update(cx, |v, cx| {
                            v.use_auto_java_and_relaunch(id_primary.clone(), cx);
                        });
                    },
                )
            }
            _ => Button::primary("crash-relaunch", tr(lang, "crash.relaunch")).on_click(
                move |_, cx| {
                    this_primary.update(cx, |v, cx| v.relaunch(id_primary.clone(), cx));
                },
            ),
        };

        let this_dismiss = cx.entity().clone();
        let card = modal_card("crash-dialog-card", card_w, rgba(0xf8717148).into())
            .pt(px(22.0))
            .px(px(22.0))
            .pb(px(18.0))
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .size(px(10.0))
                            .rounded(theme::r_pill())
                            .bg(theme::danger()),
                    )
                    .child(
                        div()
                            .font_family(theme::FONT_EDITORIAL)
                            .text_size(px(21.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme::text())
                            .child(title_text),
                    ),
            )
            .child(
                div()
                    .text_color(theme::soft())
                    .text_size(px(theme::SIZE_BASE))
                    .line_height(px(theme::SIZE_BASE * 1.45))
                    .child(body_text),
            )
            .when(!report.diagnosis.tail.is_empty(), |el| el.child(snippet))
            .child(
                div()
                    .mt(px(6.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                Button::outline("crash-console", tr(lang, "notice.openConsole"))
                                    .on_click(move |_, cx| {
                                        this_console.update(cx, |v, cx| {
                                            v.open_console(id_console.clone(), cx);
                                        });
                                    }),
                            )
                            .child(
                                Button::outline("crash-copy", tr(lang, "crash.copyReport"))
                                    .on_click(move |_, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            full_report.clone(),
                                        ));
                                        notices_copy.update(cx, |n, cx| {
                                            n.show_success(
                                                tr(lang, "crash.copiedReport"),
                                                None,
                                                cx,
                                            );
                                        });
                                    }),
                            ),
                    )
                    .child(primary_btn),
            );

        modal_backdrop(
            "crash-dialog-backdrop",
            overlay_alpha,
            move |_, cx| {
                this_dismiss.update(cx, |v, cx| v.dismiss(cx));
            },
            card,
        )
    }
}
