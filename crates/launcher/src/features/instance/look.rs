use cobble_core::instances::Instance;
use gpui::{
    AnyElement, AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement,
    KeyDownEvent, ObjectFit, ParentElement, Render, SharedString, StatefulInteractiveElement,
    Styled, StyledImage, Window, div, img, linear_color_stop, linear_gradient,
    prelude::FluentBuilder, px, rgba,
};

use crate::features::instance::icon::block_thumb_el;
use crate::i18n::{tr, tr_fmt};
use crate::render::art::{BACKGROUNDS, background_key_for};
use crate::render::blocks::{BLOCK_CATALOG, BlockDef, automatic_block, block_name};
use crate::render::textures::{
    cached_background_thumb, preload_background_thumbs, preload_block_catalog_thumbs,
};
use crate::state::store::AppStore;
use crate::theme;
use crate::ui::button::Button;
use crate::ui::empty_state::{EmptyIcon, empty_state};
use crate::ui::icon::icon;
use crate::ui::segmented::{SegmentedOption, SegmentedStyle, SegmentedTrack, segmented};
use crate::ui::text_input::{TextInput, TextInputEvent};

#[derive(Clone, Copy, PartialEq, Eq)]
enum LookMode {
    Art,
    Block,
}

pub struct LookTabView {
    instance_id: String,
    mode: LookMode,
    mode_track: SegmentedTrack,
    search: Entity<TextInput>,
    selected_idx: Option<usize>,
    preloaded: bool,
}

impl LookTabView {
    pub fn new(instance_id: String, cx: &mut Context<Self>) -> Self {
        let store = AppStore::of(cx);
        let lang = store.lang(cx);
        let search = cx.new(|cx| {
            let mut inp = TextInput::new(tr(lang, "look.search"), cx);
            inp.bare = true;
            inp.font_size = theme::SIZE_MD;
            inp
        });
        cx.subscribe(&search, |this, _, event, cx| match event {
            TextInputEvent::Change => {
                this.selected_idx = None;
                cx.notify();
            }
            TextInputEvent::Escape if !this.search.read(cx).value.is_empty() => {
                this.search
                    .update(cx, |inp, cx| inp.set_value("", false, cx));
                this.selected_idx = None;
                cx.notify();
            }
            TextInputEvent::Submit => {
                this.apply_selected(cx);
            }
            _ => {}
        })
        .detach();
        cx.observe(&store.instances, |_, _, cx| cx.notify())
            .detach();
        cx.observe(&store.settings, |this, _, cx| {
            let lang = AppStore::of(cx).lang(cx);
            this.search
                .update(cx, |inp, _| inp.set_placeholder(tr(lang, "look.search")));
            cx.notify();
        })
        .detach();

        let view = Self {
            instance_id,
            mode: LookMode::Art,
            mode_track: SegmentedTrack::new(),
            search,
            selected_idx: None,
            preloaded: false,
        };
        let rt = store.bridge.runtime.clone();
        cx.spawn(async move |this, cx| {
            let _ = rt.spawn_blocking(preload_background_thumbs).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
        view
    }

    fn ensure_preloaded(&mut self, cx: &mut Context<Self>) {
        if self.preloaded {
            return;
        }
        self.preloaded = true;
        let bridge = AppStore::of(cx).bridge;
        cx.spawn(async move |this, cx| {
            let core = bridge.core.clone();
            let _ = bridge
                .runtime
                .spawn(async move { preload_block_catalog_thumbs(&core).await })
                .await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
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

    fn choose_background(&mut self, key: Option<String>, cx: &mut Context<Self>) {
        let Some(inst) = self.current_instance(cx) else {
            return;
        };
        AppStore::of(cx)
            .instances
            .update(cx, |s, cx| s.set_look(inst.id, inst.block, key, cx));
    }

    pub fn is_search_focused(&self, window: &Window, cx: &gpui::App) -> bool {
        self.mode == LookMode::Block && self.search.read(cx).is_focused(window)
    }

    fn filtered_blocks(&self, cx: &Context<Self>) -> Vec<&'static BlockDef> {
        let filter = self.search.read(cx).value.trim().to_lowercase();
        BLOCK_CATALOG
            .iter()
            .filter(|b| filter.is_empty() || block_name(b).to_lowercase().contains(&filter))
            .collect()
    }

    fn apply_selected(&mut self, cx: &mut Context<Self>) -> bool {
        let idx = self.selected_idx.unwrap_or(0);
        match self.mode {
            LookMode::Art => {
                if idx == 0 {
                    self.choose_background(None, cx);
                    true
                } else if let Some(bg) = BACKGROUNDS.get(idx - 1) {
                    self.choose_background(Some(bg.key.to_owned()), cx);
                    true
                } else {
                    false
                }
            }
            LookMode::Block => {
                let has_auto = self.search.read(cx).value.trim().is_empty();
                let shown = self.filtered_blocks(cx);
                if has_auto && idx == 0 {
                    self.choose_block(None, cx);
                    true
                } else {
                    let block_i = if has_auto { idx - 1 } else { idx };
                    if let Some(blk) = shown.get(block_i) {
                        self.choose_block(Some(blk.id.clone()), cx);
                        true
                    } else {
                        false
                    }
                }
            }
        }
    }

    pub fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let ks = &event.keystroke;
        if ks.modifiers.platform || ks.modifiers.control || ks.modifiers.alt {
            return false;
        }
        let search_focused = self.is_search_focused(window, cx);
        let (len, cols) = match self.mode {
            LookMode::Art => (BACKGROUNDS.len() + 1, 2usize),
            LookMode::Block => {
                let has_auto = self.search.read(cx).value.trim().is_empty();
                let n = self.filtered_blocks(cx).len() + usize::from(has_auto);
                (n, 5usize)
            }
        };
        match ks.key.as_str() {
            "tab" if !search_focused => {
                self.mode = match self.mode {
                    LookMode::Art => {
                        self.ensure_preloaded(cx);
                        LookMode::Block
                    }
                    LookMode::Block => LookMode::Art,
                };
                self.selected_idx = None;
                cx.notify();
                true
            }
            "down" if len > 0 => {
                let next = match self.selected_idx {
                    None => 0,
                    Some(i) => (i + cols).min(len - 1),
                };
                self.selected_idx = Some(next);
                cx.notify();
                true
            }
            "up" if len > 0 => {
                let next = match self.selected_idx {
                    None => len - 1,
                    Some(i) => i.saturating_sub(cols),
                };
                self.selected_idx = Some(next);
                cx.notify();
                true
            }
            "right" if !search_focused && len > 0 && self.selected_idx.is_some() => {
                let cur = self.selected_idx.unwrap_or(0);
                if cur + 1 < len {
                    self.selected_idx = Some(cur + 1);
                    cx.notify();
                    true
                } else {
                    false
                }
            }
            "left" if !search_focused && len > 0 && self.selected_idx.is_some() => {
                let cur = self.selected_idx.unwrap_or(0);
                if cur > 0 {
                    self.selected_idx = Some(cur - 1);
                    cx.notify();
                    true
                } else {
                    false
                }
            }
            "enter" | "space" if !search_focused && self.selected_idx.is_some() => {
                self.apply_selected(cx)
            }
            _ => false,
        }
    }

    fn choose_block(&mut self, block: Option<String>, cx: &mut Context<Self>) {
        let Some(inst) = self.current_instance(cx) else {
            return;
        };
        AppStore::of(cx)
            .instances
            .update(cx, |s, cx| s.set_look(inst.id, block, inst.background, cx));
    }
}

impl Render for LookTabView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(instance) = self.current_instance(cx) else {
            return div().into_any_element();
        };
        let lang = AppStore::of(cx).lang(cx);
        let this_ent = cx.entity().clone();

        let seg = segmented(
            "look-mode",
            self.mode_track.clone(),
            self.mode,
            vec![
                SegmentedOption {
                    value: LookMode::Art,
                    label: tr(lang, "look.background").into(),
                },
                SegmentedOption {
                    value: LookMode::Block,
                    label: tr(lang, "look.block").into(),
                },
            ],
            SegmentedStyle::default(),
            move |next, _, cx| {
                this_ent.update(cx, |v, cx| {
                    v.mode = next;
                    v.selected_idx = None;
                    if next == LookMode::Block {
                        v.ensure_preloaded(cx);
                    }
                    cx.notify();
                });
            },
        );

        let body: AnyElement = match self.mode {
            LookMode::Art => {
                let auto_key = background_key_for(&instance.game_version, None);
                let mut cards: Vec<AnyElement> = Vec::with_capacity(BACKGROUNDS.len() + 1);
                cards.push(art_card(
                    "art-auto",
                    auto_key,
                    tr(lang, "look.auto").into(),
                    Some(
                        tr_fmt(
                            lang,
                            "look.autoHint",
                            &[("version", instance.game_version.as_str())],
                        )
                        .into(),
                    ),
                    instance.background.is_none(),
                    self.selected_idx == Some(0),
                    cx.listener(|this, _, _, cx| {
                        this.selected_idx = Some(0);
                        this.choose_background(None, cx);
                    }),
                ));

                for (idx, bg) in BACKGROUNDS.iter().enumerate() {
                    let active = instance.background.as_deref() == Some(bg.key);
                    let grid_i = idx + 1;
                    let key_owned = bg.key.to_owned();
                    cards.push(art_card(
                        ("art-item", idx),
                        bg.key,
                        bg.label.into(),
                        None,
                        active,
                        self.selected_idx == Some(grid_i),
                        cx.listener(move |this, _, _, cx| {
                            this.selected_idx = Some(grid_i);
                            this.choose_background(Some(key_owned.clone()), cx);
                        }),
                    ));
                }

                let mut rows = Vec::new();
                let mut iter = cards.into_iter();
                while let Some(first) = iter.next() {
                    let mut row = div().w_full().flex().gap(px(10.0)).child(first);
                    if let Some(second) = iter.next() {
                        row = row.child(second);
                    } else {
                        row = row.child(div().flex_1());
                    }
                    rows.push(row);
                }

                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .children(rows)
                    .into_any_element()
            }
            LookMode::Block => {
                self.ensure_preloaded(cx);
                let automatic = automatic_block(&instance.id, &instance.game_version);
                let current = instance
                    .block
                    .as_deref()
                    .and_then(|id| BLOCK_CATALOG.iter().find(|b| b.id == id).cloned())
                    .unwrap_or_else(|| automatic.clone());
                let filter = self.search.read(cx).value.trim().to_lowercase();
                let shown: Vec<&BlockDef> = BLOCK_CATALOG
                    .iter()
                    .filter(|b| filter.is_empty() || block_name(b).to_lowercase().contains(&filter))
                    .collect();

                let current_card = div()
                    .w_full()
                    .py(px(12.0))
                    .px(px(14.0))
                    .flex()
                    .items_center()
                    .gap(px(14.0))
                    .rounded(theme::r_m())
                    .bg(theme::well())
                    .border_1()
                    .border_color(theme::edge())
                    .child(
                        div()
                            .size(px(64.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(block_thumb_el(&current, 56.0)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .child(
                                div()
                                    .text_size(px(theme::SIZE_LG))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::text())
                                    .child(if instance.block.is_some() {
                                        block_name(&current)
                                    } else {
                                        tr(lang, "look.auto").to_owned()
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(px(theme::SIZE_SM))
                                    .text_color(theme::muted())
                                    .child(if instance.block.is_some() {
                                        tr(lang, "look.chosenHint").to_owned()
                                    } else {
                                        tr_fmt(
                                            lang,
                                            "look.autoHint",
                                            &[("version", instance.game_version.as_str())],
                                        )
                                    }),
                            ),
                    )
                    .when(instance.block.is_some(), |el| {
                        let this_auto = cx.entity().clone();
                        el.child(
                            Button::outline("look-use-auto", tr(lang, "look.useAuto"))
                                .small()
                                .on_click(move |_, cx| {
                                    this_auto.update(cx, |v, cx| v.choose_block(None, cx));
                                }),
                        )
                    });

                let grid_or_empty: AnyElement = if shown.is_empty() {
                    empty_state(
                        EmptyIcon::Search,
                        tr(lang, "look.noBlock"),
                        tr(lang, "empty.nameHint"),
                        true,
                        None,
                    )
                } else {
                    let mut tiles: Vec<AnyElement> = Vec::with_capacity(shown.len() + 1);
                    let has_auto = filter.is_empty();
                    if has_auto {
                        tiles.push(block_tile(
                            "blk-auto",
                            &automatic,
                            instance.block.is_none(),
                            self.selected_idx == Some(0),
                            cx.listener(|this, _, _, cx| {
                                this.selected_idx = Some(0);
                                this.choose_block(None, cx);
                            }),
                        ));
                    }
                    for (idx, blk) in shown.iter().enumerate() {
                        let active = instance.block.as_deref() == Some(blk.id.as_str());
                        let grid_i = idx + usize::from(has_auto);
                        let id_owned = blk.id.clone();
                        tiles.push(block_tile(
                            ("blk-tile", idx),
                            blk,
                            active,
                            self.selected_idx == Some(grid_i),
                            cx.listener(move |this, _, _, cx| {
                                this.selected_idx = Some(grid_i);
                                this.choose_block(Some(id_owned.clone()), cx);
                            }),
                        ));
                    }

                    const COLS: usize = 5;
                    let mut rows = Vec::new();
                    let mut iter = tiles.into_iter();
                    loop {
                        let chunk: Vec<_> = iter.by_ref().take(COLS).collect();
                        if chunk.is_empty() {
                            break;
                        }
                        let missing = COLS - chunk.len();
                        let mut row = div().w_full().flex().gap(px(8.0)).children(chunk);
                        for _ in 0..missing {
                            row = row.child(div().flex_1());
                        }
                        rows.push(row);
                    }
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .children(rows)
                        .into_any_element()
                };

                let search_focused = self.search.read(cx).is_focused(window);
                let search_bar = div()
                    .w_full()
                    .h(px(40.0))
                    .pl(px(13.0))
                    .pr(px(8.0))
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
                    .child(div().flex_1().min_w_0().child(self.search.clone()))
                    .when(!filter.is_empty(), |el| {
                        el.child(
                            div()
                                .id("look-clear-q")
                                .size(px(24.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(theme::r_pill())
                                .text_color(theme::muted())
                                .hover(|s| s.bg(rgba(0xffffff16)).text_color(theme::text()))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.search
                                        .update(cx, |inp, cx| inp.set_value("", false, cx));
                                    this.selected_idx = None;
                                    cx.notify();
                                }))
                                .child(icon("icons/close.svg", px(10.0))),
                        )
                    });

                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(current_card)
                    .child(search_bar)
                    .child(grid_or_empty)
                    .into_any_element()
            }
        };

        div()
            .w_full()
            .pt(px(4.0))
            .pb(px(16.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(div().flex().child(seg))
            .child(body)
            .into_any_element()
    }
}

fn art_card(
    id: impl Into<gpui::ElementId>,
    key: &'static str,
    title: SharedString,
    subtitle: Option<SharedString>,
    active: bool,
    focused: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let thumb = cached_background_thumb(key);
    div()
        .id(id)
        .relative()
        .flex_1()
        .min_w_0()
        .h(px(120.0))
        .rounded(theme::r_m())
        .overflow_hidden()
        .bg(theme::well())
        .when(active, |el| el.border_2().border_color(theme::text()))
        .when(!active && focused, |el| {
            el.border_2().border_color(theme::edge_focus())
        })
        .when(!active && !focused, |el| {
            el.border_1().border_color(theme::edge())
        })
        .on_click(on_click)
        .children(thumb.map(|image| {
            img(image)
                .absolute()
                .inset_0()
                .size_full()
                .object_fit(ObjectFit::Cover)
        }))
        .child(div().absolute().inset_0().bg(linear_gradient(
            180.0,
            linear_color_stop(rgba(0x00000000), 0.45),
            linear_color_stop(rgba(0x000000b3), 1.0),
        )))
        .child(
            div()
                .absolute()
                .left(px(10.0))
                .right(px(10.0))
                .bottom(px(8.0))
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(px(theme::SIZE_MD))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme::text())
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(title),
                )
                .when_some(subtitle, |el, sub| {
                    el.child(
                        div()
                            .text_size(px(theme::SIZE_XS))
                            .text_color(theme::soft())
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .child(sub),
                    )
                }),
        )
        .when(active, |el| el.child(tick_badge(20.0, 12.0, 8.0)))
        .into_any_element()
}

fn block_tile(
    id: impl Into<gpui::ElementId>,
    block: &BlockDef,
    active: bool,
    focused: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .relative()
        .flex_1()
        .min_w_0()
        .py(px(10.0))
        .px(px(6.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme::r_m())
        .bg(if focused {
            theme::well_hover()
        } else {
            theme::well()
        })
        .when(active, |el| el.border_2().border_color(theme::accent()))
        .when(!active && focused, |el| {
            el.border_2().border_color(theme::edge_focus())
        })
        .when(!active && !focused, |el| {
            el.border_1().border_color(theme::edge())
        })
        .hover(|s| s.bg(theme::well_hover()))
        .on_click(on_click)
        .child(block_thumb_el(block, 44.0))
        .when(active, |el| el.child(tick_badge(16.0, 10.0, 6.0)))
        .into_any_element()
}

fn tick_badge(size: f32, icon_sz: f32, inset: f32) -> AnyElement {
    div()
        .absolute()
        .top(px(inset))
        .right(px(inset))
        .size(px(size))
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme::r_pill())
        .bg(theme::text())
        .text_color(rgba(0x111111ff))
        .child(icon("icons/check.svg", px(icon_sz)))
        .into_any_element()
}
