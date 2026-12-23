use cobble_core::instances::ContentKind;
use gpui::{
    AnyElement, Context, Div, Entity, FontWeight, InteractiveElement, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px, rgba,
};

use super::actions::GuardAction;
use super::filters::kind_tag;
use super::{ContentMode, ContentTabView, IRIS_PROJECT};
use crate::features::instance::content_menu::render_content_menu;
use crate::i18n::{Language, tr};
use crate::state::store::AppStore;
use crate::theme;
use crate::ui::button::Button;
use crate::ui::empty_state::{EmptyIcon, empty_state};
use crate::ui::icon::icon;
use crate::ui::segmented::{SegmentedOption, SegmentedStyle, segmented};

impl ContentTabView {
    pub(super) fn command_bar(
        &self,
        has_query: bool,
        mode: ContentMode,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let search_focused = self.search_input.read(cx).is_focused(window);
        div()
            .w_full()
            .h(px(40.0))
            .mb(px(10.0))
            .pl(px(13.0))
            .pr(px(6.0))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.0))
            .rounded(theme::r_m())
            .bg(if search_focused {
                rgba(0xffffff0e)
            } else {
                rgba(0xffffff09)
            })
            .border_1()
            .border_color(if search_focused {
                theme::edge_focus()
            } else {
                theme::edge()
            })
            .child(
                div()
                    .flex_none()
                    .text_color(if search_focused {
                        theme::soft()
                    } else {
                        theme::faint()
                    })
                    .child(icon("icons/search.svg", px(15.0))),
            )
            .child(div().flex_1().min_w_0().child(self.search_input.clone()))
            .when(has_query, |bar| {
                bar.child(
                    div()
                        .id("ct-clear-q")
                        .size(px(24.0))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(theme::r_pill())
                        .text_color(theme::muted())
                        .hover(|s| s.bg(rgba(0xffffff16)).text_color(theme::text()))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.search_input
                                .update(cx, |inp, cx| inp.set_value("", false, cx));
                            this.selected_idx = None;
                            this.schedule_search(0, 0, cx);
                        }))
                        .child(icon("icons/close.svg", px(10.0))),
                )
            })
            .when(mode == ContentMode::Browse, |bar| {
                let has_categories = !self.category_picker.read(cx).options.is_empty();
                bar.child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(2.0))
                        .pl(px(8.0))
                        .border_l_1()
                        .border_color(theme::edge())
                        .when(has_categories, |el| {
                            el.child(self.category_picker.clone())
                                .child(div().w(px(1.0)).h(px(12.0)).mx(px(2.0)).bg(theme::edge()))
                        })
                        .child(self.sort_select.clone())
                        .when(self.kind == ContentKind::Mod, |el| {
                            el.child(div().w(px(1.0)).h(px(12.0)).mx(px(2.0)).bg(theme::edge()))
                                .child(self.side_select.clone())
                        }),
                )
            })
    }

    pub(super) fn mode_bar(
        &self,
        installed_count: usize,
        kind_updates: Vec<(String, String)>,
        locked: bool,
        lang: Language,
        cx: &mut Context<Self>,
    ) -> Div {
        let mode = self.mode;
        let update_all_btn = if !kind_updates.is_empty() {
            let label = format!("{} ({})", tr(lang, "updates.all"), kind_updates.len());
            let pairs = kind_updates;
            let this_ent = cx.entity().clone();
            Some(
                Button::primary("ct-upd-all", label)
                    .small()
                    .disabled(locked || !self.updating.is_empty())
                    .on_click(move |_, cx| {
                        this_ent.update(cx, |v, cx| v.update_items(pairs.clone(), cx));
                    }),
            )
        } else {
            None
        };

        let this_mode = cx.entity().clone();
        let installed_label = if installed_count == 0 {
            tr(lang, "content.tabInstalled").to_owned()
        } else {
            format!("{} ({})", tr(lang, "content.tabInstalled"), installed_count)
        };
        div()
            .flex_none()
            .mb(px(8.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .child(segmented(
                "ct-mode",
                self.mode_track.clone(),
                mode,
                vec![
                    SegmentedOption {
                        value: ContentMode::Installed,
                        label: installed_label.into(),
                    },
                    SegmentedOption {
                        value: ContentMode::Browse,
                        label: tr(lang, "content.tabBrowse").into(),
                    },
                ],
                SegmentedStyle {
                    small: true,
                    plain: false,
                    ..SegmentedStyle::default()
                },
                move |next, _, cx| {
                    this_mode.update(cx, |v, cx| {
                        v.mode = next;
                        v.mode_chosen = true;
                        v.expanded = true;
                        v.selected_idx = None;
                        cx.notify();
                    });
                },
            ))
            .when(mode == ContentMode::Installed, |el| {
                el.children(update_all_btn)
            })
    }

    pub(super) fn browse_empty(
        &self,
        has_query: bool,
        lang: Language,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.failed {
            let this_retry = cx.entity().clone();
            let retry_btn = Button::outline("ct-retry", tr(lang, "common.retry"))
                .small()
                .on_click(move |_, cx| {
                    this_retry.update(cx, |v, cx| v.schedule_search(0, 0, cx));
                });
            empty_state(
                EmptyIcon::Offline,
                tr(lang, "empty.offline"),
                tr(lang, "empty.offlineHint"),
                true,
                Some(retry_btn),
            )
        } else {
            let not_found_key = match self.kind {
                ContentKind::Mod => "empty.mods",
                ContentKind::Shader => "empty.shaders",
                ContentKind::Resourcepack => "empty.resourcepacks",
            };
            let has_filter = has_query || !self.category.is_empty() || self.side.is_some();
            let clear_btn = has_filter.then(|| {
                let this_clear = cx.entity().clone();
                Button::outline("ct-clear-empty", tr(lang, "content.clearSearch"))
                    .small()
                    .on_click(move |_, cx| {
                        this_clear.update(cx, |v, cx| {
                            v.search_input
                                .update(cx, |i, cx| i.set_value("", false, cx));
                            v.category.clear();
                            v.side = None;
                            v.side_select.update(cx, |s, cx| s.set_value("", cx));
                            v.category_picker.update(cx, |p, cx| {
                                p.value.clear();
                                cx.notify();
                            });
                            v.selected_idx = None;
                            v.schedule_search(0, 0, cx);
                        });
                    })
            });
            empty_state(
                EmptyIcon::Search,
                tr(lang, not_found_key),
                tr(lang, "empty.searchHint"),
                true,
                clear_btn,
            )
        }
    }

    pub(super) fn context_menu(
        &self,
        instance_id: &str,
        locked: bool,
        lang: Language,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        self.item_menu.as_ref().map(|menu| {
            let item_t = menu.item.clone();
            let item_r = menu.item.clone();
            let this_t = cx.entity().clone();
            let this_r = cx.entity().clone();
            let this_arm = cx.entity().clone();
            let this_close = cx.entity().clone();
            render_content_menu(
                menu,
                instance_id.to_owned(),
                locked,
                lang,
                window,
                move |_, cx| {
                    this_t.update(cx, |v, cx| v.guarded(&item_t, GuardAction::Toggle, cx));
                },
                move |_, cx| {
                    this_r.update(cx, |v, cx| v.guarded(&item_r, GuardAction::Remove, cx));
                },
                move |_, cx| {
                    this_arm.update(cx, |v, cx| {
                        if let Some(ref mut m) = v.item_menu {
                            m.armed = true;
                            cx.notify();
                        }
                    });
                },
                move |_, cx| {
                    this_close.update(cx, |v, cx| {
                        v.item_menu = None;
                        cx.notify();
                    });
                },
            )
        })
    }

    pub(super) fn source_footer(
        &self,
        locked: bool,
        lang: Language,
        cx: &mut Context<Self>,
    ) -> Div {
        let kind_str = kind_tag(self.kind);

        div()
            .mt(px(4.0))
            .mb(px(8.0))
            .mx(px(2.0))
            .flex()
            .flex_wrap()
            .items_center()
            .text_color(theme::muted())
            .text_size(px(theme::SIZE_SM))
            .line_height(px(theme::SIZE_SM * 1.5))
            .child(tr(lang, "content.sourceLead"))
            .child(
                div()
                    .id("ct-cf")
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::text())
                    .underline()
                    .on_click(move |_, _, cx| {
                        if let Ok(url) = cobble_core::links::curseforge_search_url(kind_str) {
                            cx.open_url(&url);
                        }
                    })
                    .child("CurseForge"),
            )
            .child(tr(lang, "content.sourceMiddle"))
            .child(
                div()
                    .id("ct-import")
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if locked {
                        theme::faint()
                    } else {
                        theme::text()
                    })
                    .underline()
                    .when(!locked, |d| {
                        d.on_click(cx.listener(|this, _, _, cx| {
                            this.pick_import_files(cx);
                        }))
                    })
                    .child(tr(lang, "content.sourceImport")),
            )
            .child(tr(lang, "content.sourceTail"))
    }
}

pub(super) fn iris_row(
    inst_id: String,
    installing_iris: bool,
    locked: bool,
    lang: Language,
) -> Div {
    div()
        .w_full()
        .min_h(px(46.0))
        .py(px(5.0))
        .flex()
        .items_center()
        .gap(px(11.0))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::text())
                .child(tr(lang, "drawer.needIris")),
        )
        .child(
            Button::primary(
                "ct-iris",
                if installing_iris {
                    tr(lang, "common.installing")
                } else {
                    tr(lang, "common.install")
                },
            )
            .disabled(locked || installing_iris)
            .on_click(move |_, cx| {
                AppStore::of(cx).install_content(
                    inst_id.clone(),
                    IRIS_PROJECT.to_owned(),
                    None,
                    cx,
                );
            }),
        )
}

pub(super) fn installed_empty(lang: Language, view: Entity<ContentTabView>) -> AnyElement {
    empty_state(
        EmptyIcon::Package,
        tr(lang, "empty.installed"),
        tr(lang, "empty.browseHint"),
        true,
        Some(
            Button::primary("ct-go-browse", tr(lang, "content.tabBrowse"))
                .small()
                .on_click(move |_, cx| {
                    view.update(cx, |v, cx| {
                        v.mode = ContentMode::Browse;
                        v.mode_chosen = true;
                        v.selected_idx = None;
                        cx.notify();
                    });
                }),
        ),
    )
}

pub(super) fn installed_no_match(lang: Language, view: Entity<ContentTabView>) -> AnyElement {
    empty_state(
        EmptyIcon::Search,
        tr(lang, "empty.installedSearchHint"),
        tr(lang, "empty.nameHint"),
        true,
        Some(
            Button::outline("ct-search-in-browse", tr(lang, "content.searchInBrowse"))
                .small()
                .on_click(move |_, cx| {
                    view.update(cx, |v, cx| {
                        v.mode = ContentMode::Browse;
                        v.mode_chosen = true;
                        v.selected_idx = None;
                        v.schedule_search(0, 0, cx);
                    });
                }),
        ),
    )
}
