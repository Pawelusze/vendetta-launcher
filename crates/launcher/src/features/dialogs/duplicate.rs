use std::time::Instant;

use cobble_core::instances::Instance;
use cobble_core::instances::library::Part;
use gpui::{
    AppContext, Context, Entity, Focusable, FontWeight, IntoElement, ParentElement, Render, Styled,
    Window, div, prelude::FluentBuilder, px,
};

use crate::i18n::{tr, tr_fmt};
use crate::state::store::AppStore;
use crate::theme;
use crate::ui::button::Button;
use crate::ui::checkbox::checkbox;
use crate::ui::modal::{modal_backdrop, modal_card, modal_fade_alpha};
use crate::ui::text_input::{TextInput, TextInputEvent};

const PARTS: [(Part, &str); 7] = [
    (Part::Worlds, "copy.worlds"),
    (Part::Servers, "copy.servers"),
    (Part::Mods, "copy.mods"),
    (Part::Textures, "copy.textures"),
    (Part::Shaders, "copy.shaders"),
    (Part::Settings, "copy.settings"),
    (Part::Screenshots, "copy.screenshots"),
];

pub struct DuplicateDialogView {
    instance: Instance,
    name_input: Entity<TextInput>,
    chosen: [bool; 7],
    autofocused: bool,
    opened_at: Instant,
}

impl DuplicateDialogView {
    pub fn new(instance: Instance, cx: &mut Context<Self>) -> Self {
        let store = AppStore::of(cx);
        let lang = store.lang(cx);
        let initial_name = tr_fmt(lang, "instance.copyName", &[("name", &instance.name)]);
        let name_input = cx.new(|cx| {
            let mut inp = TextInput::new(tr(lang, "instance.name"), cx);
            inp.max_len = Some(48);
            inp.set_value(initial_name, false, cx);
            inp
        });

        cx.subscribe(&name_input, |this, _, event, cx| match event {
            TextInputEvent::Submit => this.submit(cx),
            TextInputEvent::Escape => this.close(cx),
            _ => {}
        })
        .detach();

        cx.observe(&store.settings, |this, _, cx| {
            let lang = AppStore::of(cx).lang(cx);
            this.name_input
                .update(cx, |inp, _| inp.set_placeholder(tr(lang, "instance.name")));
            cx.notify();
        })
        .detach();

        Self {
            instance,
            name_input,
            chosen: [true; 7],
            autofocused: false,
            opened_at: Instant::now(),
        }
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        AppStore::of(cx).ui.update(cx, |u, cx| {
            u.duplicating = None;
            cx.notify();
        });
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let trimmed = self.name_input.read(cx).value.trim().to_owned();
        let name = if trimmed.is_empty() {
            self.instance.name.clone()
        } else {
            trimmed
        };
        let selected: Vec<Part> = PARTS
            .iter()
            .enumerate()
            .filter_map(|(i, (part, _))| self.chosen[i].then_some(*part))
            .collect();
        let id = self.instance.id.clone();
        AppStore::of(cx)
            .instances
            .update(cx, |insts, cx| insts.duplicate(id, name, selected, cx));
    }
}

impl Render for DuplicateDialogView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.autofocused {
            self.autofocused = true;
            self.name_input.focus_handle(cx).focus(window, cx);
        }

        let lang = AppStore::of(cx).lang(cx);
        let overlay_alpha = modal_fade_alpha(self.opened_at, window);

        let vw = f32::from(window.viewport_size().width);
        let card_w = 380.0_f32.min((vw - 32.0).max(260.0));

        let mut group = div()
            .rounded(theme::r_l())
            .bg(theme::raised())
            .border_1()
            .border_color(theme::edge())
            .overflow_hidden()
            .flex()
            .flex_col();

        for (idx, (_, key)) in PARTS.iter().enumerate() {
            let checked = self.chosen[idx];
            let this_ent = cx.entity().clone();
            let row = div()
                .min_h(px(42.0))
                .px(px(16.0))
                .py(px(8.0))
                .flex()
                .items_center()
                .when(idx > 0, |el| el.border_t_1().border_color(theme::edge()))
                .child(checkbox(
                    ("dup-part", idx),
                    checked,
                    tr(lang, key),
                    move |_, cx| {
                        this_ent.update(cx, |v, cx| {
                            v.chosen[idx] = !v.chosen[idx];
                            cx.notify();
                        });
                    },
                ));
            group = group.child(row);
        }

        let this_cancel = cx.entity().clone();
        let this_submit = cx.entity().clone();

        let this_close = cx.entity().clone();
        let card = modal_card("duplicate-dialog-card", card_w, theme::edge())
            .p(px(22.0))
            .gap(px(14.0))
            .child(
                div()
                    .font_family(theme::FONT_EDITORIAL)
                    .text_size(px(21.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme::text())
                    .child(tr(lang, "copy.title")),
            )
            .child(self.name_input.clone())
            .child(group)
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(10.0))
                    .child(
                        Button::outline("dup-cancel", tr(lang, "common.cancel")).on_click(
                            move |_, cx| {
                                this_cancel.update(cx, |v, cx| v.close(cx));
                            },
                        ),
                    )
                    .child(
                        Button::primary("dup-submit", tr(lang, "instance.duplicate")).on_click(
                            move |_, cx| {
                                this_submit.update(cx, |v, cx| v.submit(cx));
                            },
                        ),
                    ),
            );

        modal_backdrop(
            "duplicate-dialog-backdrop",
            overlay_alpha,
            move |_, cx| {
                this_close.update(cx, |v, cx| v.close(cx));
            },
            card,
        )
    }
}
