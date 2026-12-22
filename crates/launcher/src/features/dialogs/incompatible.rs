use std::time::Instant;

use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::i18n::tr;
use crate::state::store::AppStore;
use crate::theme;
use crate::ui::button::Button;
use crate::ui::modal::{modal_backdrop, modal_card, modal_fade_alpha};

pub struct IncompatibleDialogView {
    opened_at: Instant,
}

impl IncompatibleDialogView {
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
            u.incompatible = None;
            cx.notify();
        });
    }

    fn confirm(&mut self, cx: &mut Context<Self>) {
        AppStore::of(cx)
            .content
            .update(cx, |c, cx| c.disable_incompatible_and_play(cx));
    }
}

impl Render for IncompatibleDialogView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let store = AppStore::of(cx);
        let Some(report) = store.ui.read(cx).incompatible.clone() else {
            return div().into_any_element();
        };

        let lang = store.lang(cx);
        let overlay_alpha = modal_fade_alpha(self.opened_at, window);

        let vw = f32::from(window.viewport_size().width);
        let card_w = 420.0_f32.min((vw - 32.0).max(260.0));

        let mut list = div()
            .id("incompatible-list")
            .max_h(px(180.0))
            .overflow_y_scroll()
            .px(px(14.0))
            .py(px(10.0))
            .rounded(theme::r_m())
            .bg(theme::well())
            .border_1()
            .border_color(theme::edge())
            .flex()
            .flex_col()
            .gap(px(6.0));

        for name in report.names {
            list = list.child(
                div()
                    .text_color(theme::warning())
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(name),
            );
        }

        let this_cancel = cx.entity().clone();
        let this_console = cx.entity().clone();
        let id_console = report.instance_id.clone();
        let this_confirm = cx.entity().clone();

        let this_dismiss = cx.entity().clone();
        let card = modal_card("incompatible-dialog-card", card_w, theme::edge())
            .pt(px(22.0))
            .px(px(22.0))
            .pb(px(18.0))
            .gap(px(12.0))
            .child(
                div()
                    .font_family(theme::FONT_EDITORIAL)
                    .text_size(px(21.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme::text())
                    .child(tr(lang, "incompatible.title")),
            )
            .child(
                div()
                    .text_color(theme::soft())
                    .text_size(px(theme::SIZE_BASE))
                    .line_height(px(theme::SIZE_BASE * 1.45))
                    .child(tr(lang, "incompatible.body")),
            )
            .child(list)
            .child(
                div()
                    .mt(px(6.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .child(
                        Button::outline("incompat-console", tr(lang, "notice.openConsole"))
                            .on_click(move |_, cx| {
                                this_console.update(cx, |v, cx| v.dismiss(cx));
                                AppStore::of(cx).open_console_errors(id_console.clone(), cx);
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                Button::outline("incompat-cancel", tr(lang, "common.cancel"))
                                    .on_click(move |_, cx| {
                                        this_cancel.update(cx, |v, cx| v.dismiss(cx));
                                    }),
                            )
                            .child(
                                Button::primary(
                                    "incompat-confirm",
                                    tr(lang, "incompatible.confirm"),
                                )
                                .on_click(move |_, cx| {
                                    this_confirm.update(cx, |v, cx| v.confirm(cx));
                                }),
                            ),
                    ),
            );

        modal_backdrop(
            "incompatible-dialog-backdrop",
            overlay_alpha,
            move |_, cx| {
                this_dismiss.update(cx, |v, cx| v.dismiss(cx));
            },
            card,
        )
    }
}
