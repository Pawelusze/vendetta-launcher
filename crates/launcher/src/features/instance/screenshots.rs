use cobble_core::instances::library::LibraryFolder;
use cobble_core::instances::library::{self, Screenshot};
use cobble_core::paths::Paths;
use gpui::{
    Context, InteractiveElement, IntoElement, ObjectFit, ParentElement, Render,
    StatefulInteractiveElement, Styled, StyledImage, Window, div, img, px, rgba,
};

use crate::features::instance::library::{LibraryList, LibraryTab, image_key};
use crate::i18n::tr;
use crate::render::textures::cached_local_image;
use crate::state::store::AppStore;
use crate::theme;
use crate::ui::empty_state::{EmptyIcon, empty_state};
use crate::ui::icon::icon;

pub struct ScreenshotsTabView {
    list: LibraryList<Screenshot>,
}

impl LibraryTab for ScreenshotsTabView {
    type Item = Screenshot;
    const FOLDER: LibraryFolder = LibraryFolder::Screenshots;

    fn load(paths: &Paths, instance_id: &str) -> Vec<Screenshot> {
        library::screenshots(paths, instance_id)
    }

    fn list(&mut self) -> &mut LibraryList<Screenshot> {
        &mut self.list
    }
}

impl ScreenshotsTabView {
    pub fn new(instance_id: String, cx: &mut Context<Self>) -> Self {
        let mut view = Self {
            list: LibraryList::new(instance_id),
        };
        view.start(cx);
        view
    }
}

impl Render for ScreenshotsTabView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let store = AppStore::of(cx);
        let lang = store.lang(cx);
        let Some(ref shots) = self.list.items else {
            return div().into_any_element();
        };
        if shots.is_empty() {
            return empty_state(
                EmptyIcon::Screenshots,
                tr(lang, "screenshots.empty"),
                tr(lang, "empty.screenshotsHint"),
                true,
                None,
            );
        }

        let shots_snap = shots.clone();
        for shot in &shots_snap {
            self.ensure_image(&shot.path, 360, false, cx);
        }

        let mut grid_rows = Vec::new();
        for (row_idx, pair) in shots_snap.chunks(2).enumerate() {
            let mut row = div().w_full().flex().gap(px(10.0));
            for (col_idx, shot) in pair.iter().enumerate() {
                let idx = row_idx * 2 + col_idx;
                let thumb = cached_local_image(&image_key(&shot.path, 360));
                let armed = self.list.is_armed(&shot.name);
                let name_open = shot.name.clone();
                let name_del = shot.name.clone();
                let inst_open = self.list.instance_id.clone();
                let bridge_open = store.bridge.clone();

                let card =
                    div()
                        .relative()
                        .flex_1()
                        .min_w_0()
                        .h(px(110.0))
                        .rounded(theme::r_m())
                        .overflow_hidden()
                        .bg(theme::well())
                        .border_1()
                        .border_color(theme::edge())
                        .child(
                            div()
                                .id(("shot-open", idx))
                                .size_full()
                                .on_click(move |_, _, cx| {
                                    if let Ok(path) = bridge_open.core.library_item_path(
                                        &inst_open,
                                        LibraryFolder::Screenshots,
                                        &name_open,
                                    ) {
                                        cx.open_with_system(&path);
                                    }
                                })
                                .children(thumb.map(|image| {
                                    img(image).size_full().object_fit(ObjectFit::Cover)
                                })),
                        )
                        .child(
                            div()
                                .id(("shot-del", idx))
                                .absolute()
                                .top(px(6.0))
                                .right(px(6.0))
                                .size(px(28.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(theme::r_pill())
                                .bg(rgba(0x00000099))
                                .border_1()
                                .border_color(theme::edge())
                                .text_color(if armed {
                                    theme::danger()
                                } else {
                                    theme::soft()
                                })
                                .hover(|s| {
                                    s.bg(rgba(0x000000bf)).text_color(if armed {
                                        theme::danger()
                                    } else {
                                        theme::text()
                                    })
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.trash(name_del.clone(), cx);
                                }))
                                .child(icon("icons/close.svg", px(11.0))),
                        );
                row = row.child(card);
            }
            if pair.len() == 1 {
                row = row.child(div().flex_1());
            }
            grid_rows.push(row);
        }

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .children(grid_rows)
            .into_any_element()
    }
}
