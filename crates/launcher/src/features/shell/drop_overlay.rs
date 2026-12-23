use std::time::Instant;

use cobble_core::instances::library::DroppedFile;
use gpui::{
    AnyElement, App, DispatchPhase, FileDropEvent, FontWeight, Hsla, IntoElement, ParentElement,
    Rgba, Styled, Window, canvas, div, linear_color_stop, linear_gradient, prelude::FluentBuilder,
    px, rgba,
};

use crate::anim;
use crate::i18n::{Language, tr, tr_fmt};
use crate::theme;

const FADE_MS: f32 = 160.0;
const RISE_MS: f32 = 220.0;
const UNUSABLE_TINT: u32 = 0x8c8c96ff;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DropCounts {
    pub instance: usize,
    pub mods: usize,
    pub resourcepack: usize,
    pub shader: usize,
    pub unknown: usize,
}

impl DropCounts {
    pub fn from_kinds(kinds: &[DroppedFile]) -> Self {
        let mut out = Self::default();
        for &kind in kinds {
            match kind {
                DroppedFile::Instance => out.instance += 1,
                DroppedFile::Mod => out.mods += 1,
                DroppedFile::Resourcepack => out.resourcepack += 1,
                DroppedFile::Shader => out.shader += 1,
                DroppedFile::Unknown => out.unknown += 1,
            }
        }
        out
    }

    pub fn content(self) -> usize {
        self.mods + self.resourcepack + self.shader
    }

    pub fn usable(self, has_target: bool) -> bool {
        self.instance > 0 || (self.content() > 0 && has_target)
    }

    pub fn detail_parts(self, lang: Language) -> Vec<String> {
        let mut parts = Vec::new();
        if self.mods > 0 {
            parts.push(tr_fmt(
                lang,
                "drop.mods",
                &[("count", &self.mods.to_string())],
            ));
        }
        if self.resourcepack > 0 {
            parts.push(tr_fmt(
                lang,
                "drop.packs",
                &[("count", &self.resourcepack.to_string())],
            ));
        }
        if self.shader > 0 {
            parts.push(tr_fmt(
                lang,
                "drop.shaders",
                &[("count", &self.shader.to_string())],
            ));
        }
        if self.instance > 0 {
            parts.push(tr_fmt(
                lang,
                "drop.instances",
                &[("count", &self.instance.to_string())],
            ));
        }
        parts
    }

    pub fn title(self, lang: Language, target: Option<&str>) -> String {
        if self.content() > 0
            && let Some(name) = target
        {
            tr_fmt(lang, "drop.toInstance", &[("name", name)])
        } else if self.instance > 0 {
            tr(lang, "drop.newInstance").to_owned()
        } else {
            tr(lang, "drop.unknown").to_owned()
        }
    }
}

fn with_alpha(c: Rgba, alpha: f32) -> Hsla {
    Rgba {
        r: c.r,
        g: c.g,
        b: c.b,
        a: alpha.clamp(0.0, 1.0),
    }
    .into()
}

pub fn render_drop_overlay(
    tint: Hsla,
    counts: DropCounts,
    target: Option<&str>,
    opened_at: Instant,
    lang: Language,
    on_exit: impl Fn(&mut App) + 'static,
    window: &mut Window,
) -> AnyElement {
    let usable = counts.usable(target.is_some());
    let effective_tint: Rgba = if usable {
        tint.into()
    } else {
        rgba(UNUSABLE_TINT)
    };
    let scrim = rgba(0x0300008c);

    let rim_color = with_alpha(effective_tint, 0.30);
    let glow_edge = with_alpha(effective_tint, 0.13);
    let glow_clear = with_alpha(effective_tint, 0.0);
    let card_border = with_alpha(effective_tint, 0.22);
    let card_glow = with_alpha(effective_tint, 0.16);

    let elapsed_ms = opened_at.elapsed().as_secs_f32() * 1000.0;
    let reduced = anim::reduced_motion();

    let (backdrop_alpha, card_alpha, card_offset_y) = if reduced {
        (1.0, 1.0, 0.0)
    } else {
        if elapsed_ms < RISE_MS {
            window.request_animation_frame();
        }
        let fade_p = (elapsed_ms / FADE_MS).clamp(0.0, 1.0);
        let rise_p = (elapsed_ms / RISE_MS).clamp(0.0, 1.0);
        let rise_e = anim::DROP_RISE.eval(rise_p);
        (
            anim::EASE_OUT.eval(fade_p),
            rise_e.clamp(0.0, 1.0),
            8.0 * (1.0 - rise_e),
        )
    };

    let title = counts.title(lang, target);
    let detail = counts.detail_parts(lang).join(" · ");

    let card = div()
        .relative()
        .top(px(card_offset_y))
        .opacity(card_alpha)
        .min_w(px(220.0))
        .max_w(px(440.0))
        .px(px(24.0))
        .py(px(16.0))
        .rounded(theme::r_l())
        .bg(rgba(0x0c0b0ef2))
        .border_1()
        .border_color(card_border)
        .shadow(vec![
            theme::drop_shadow(14.0, 36.0, rgba(0x00000099)),
            theme::drop_shadow(0.0, 28.0, card_glow),
        ])
        .flex()
        .flex_col()
        .items_center()
        .gap(px(4.0))
        .child(
            div()
                .font_family(theme::FONT_EDITORIAL)
                .text_size(px(16.0))
                .font_weight(FontWeight::BOLD)
                .line_height(px(20.0))
                .text_color(theme::text())
                .truncate()
                .child(title),
        )
        .when(!detail.is_empty(), |el| {
            el.child(
                div()
                    .text_size(px(theme::SIZE_SM))
                    .text_color(theme::muted())
                    .truncate()
                    .child(detail),
            )
        });

    let exit_watcher = canvas(
        |_, _, _| (),
        move |_, _, window, _| {
            let on_exit = std::rc::Rc::new(on_exit);
            window.on_mouse_event::<FileDropEvent>(move |ev, phase, _, cx| {
                if phase == DispatchPhase::Bubble && matches!(ev, FileDropEvent::Exited) {
                    on_exit(cx);
                }
            });
        },
    )
    .absolute()
    .size_0();

    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(scrim)
        .border_1()
        .border_color(rim_color)
        .opacity(backdrop_alpha)
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(px(56.0))
                .bg(linear_gradient(
                    180.0,
                    linear_color_stop(glow_edge, 0.0),
                    linear_color_stop(glow_clear, 1.0),
                )),
        )
        .child(
            div()
                .absolute()
                .bottom_0()
                .left_0()
                .right_0()
                .h(px(56.0))
                .bg(linear_gradient(
                    0.0,
                    linear_color_stop(glow_edge, 0.0),
                    linear_color_stop(glow_clear, 1.0),
                )),
        )
        .child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left_0()
                .w(px(56.0))
                .bg(linear_gradient(
                    90.0,
                    linear_color_stop(glow_edge, 0.0),
                    linear_color_stop(glow_clear, 1.0),
                )),
        )
        .child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .right_0()
                .w(px(56.0))
                .bg(linear_gradient(
                    270.0,
                    linear_color_stop(glow_edge, 0.0),
                    linear_color_stop(glow_clear, 1.0),
                )),
        )
        .child(card)
        .child(exit_watcher)
        .into_any_element()
}
