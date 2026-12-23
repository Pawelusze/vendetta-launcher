use cobble_core::instances::library::LibraryFolder;
use cobble_core::instances::library::{self, World};
use cobble_core::paths::Paths;
use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div, img, prelude::FluentBuilder, px, rgba,
};

use crate::features::instance::library::{LibraryList, LibraryTab, image_key};
use crate::i18n::{Language, tr};
use crate::render::textures::cached_local_image;
use crate::state::store::AppStore;
use crate::theme;
use crate::ui::button::Button;
use crate::ui::empty_state::{EmptyIcon, empty_state};

pub struct WorldsTabView {
    list: LibraryList<World>,
    selected_idx: Option<usize>,
}

impl LibraryTab for WorldsTabView {
    type Item = World;
    const FOLDER: LibraryFolder = LibraryFolder::Saves;

    fn load(paths: &Paths, instance_id: &str) -> Vec<World> {
        library::worlds(paths, instance_id)
    }

    fn list(&mut self) -> &mut LibraryList<World> {
        &mut self.list
    }
}

impl WorldsTabView {
    pub fn new(instance_id: String, cx: &mut Context<Self>) -> Self {
        let mut view = Self {
            list: LibraryList::new(instance_id),
            selected_idx: None,
        };
        view.start(cx);
        view
    }

    pub fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let ks = &event.keystroke;
        if ks.modifiers.platform || ks.modifiers.control || ks.modifiers.alt {
            return false;
        }
        let len = self.list.items.as_ref().map_or(0, Vec::len);
        if len == 0 {
            return false;
        }
        match ks.key.as_str() {
            "down" => {
                let next = match self.selected_idx {
                    None => 0,
                    Some(i) => (i + 1).min(len - 1),
                };
                self.selected_idx = Some(next);
                cx.notify();
                true
            }
            "up" => {
                let next = match self.selected_idx {
                    None => len - 1,
                    Some(i) => i.saturating_sub(1),
                };
                self.selected_idx = Some(next);
                cx.notify();
                true
            }
            "enter" => {
                let Some(idx) = self.selected_idx else {
                    return false;
                };
                if let Some(world) = self.list.items.as_ref().and_then(|w| w.get(idx))
                    && let Ok(path) = AppStore::of(cx).bridge.core.library_item_path(
                        &self.list.instance_id,
                        LibraryFolder::Saves,
                        &world.folder,
                    )
                {
                    cx.reveal_path(&path);
                    return true;
                }
                false
            }
            "backspace" | "delete" => {
                let Some(idx) = self.selected_idx else {
                    return false;
                };
                if let Some(folder) = self
                    .list
                    .items
                    .as_ref()
                    .and_then(|w| w.get(idx))
                    .map(|w| w.folder.clone())
                {
                    self.trash(folder, cx);
                    return true;
                }
                false
            }
            _ => false,
        }
    }
}

impl Render for WorldsTabView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let store = AppStore::of(cx);
        let lang = store.lang(cx);
        let Some(ref worlds) = self.list.items else {
            return div().into_any_element();
        };
        if worlds.is_empty() {
            return empty_state(
                EmptyIcon::Worlds,
                tr(lang, "worlds.empty"),
                tr(lang, "empty.worldsHint"),
                true,
                None,
            );
        }

        let worlds_snap = worlds.clone();
        for path in worlds_snap.iter().filter_map(|w| w.icon.as_deref()) {
            self.ensure_image(path, 80, true, cx);
        }

        let mut rows = Vec::with_capacity(worlds_snap.len());
        for (idx, world) in worlds_snap.into_iter().enumerate() {
            let icon_el = world
                .icon
                .as_ref()
                .and_then(|p| cached_local_image(&image_key(p, 80)))
                .map(|image| {
                    div()
                        .size(px(40.0))
                        .flex_none()
                        .rounded(theme::r_s())
                        .overflow_hidden()
                        .border_1()
                        .border_color(theme::edge())
                        .child(img(image).size(px(40.0)))
                        .into_any_element()
                })
                .unwrap_or_else(|| {
                    div()
                        .size(px(40.0))
                        .flex_none()
                        .rounded(theme::r_s())
                        .bg(theme::well())
                        .border_1()
                        .border_color(theme::edge())
                        .into_any_element()
                });

            let folder_open = world.folder.clone();
            let folder_del = world.folder.clone();
            let inst_open = self.list.instance_id.clone();
            let bridge_open = store.bridge.clone();
            let armed = self.list.is_armed(&world.folder);
            let is_selected = self.selected_idx == Some(idx);
            let this_del = cx.entity().clone();

            rows.push(
                div()
                    .id(("world-row", idx))
                    .w_full()
                    .min_h(px(58.0))
                    .px(px(10.0))
                    .py(px(6.0))
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .rounded(theme::r_m())
                    .bg(if is_selected {
                        rgba(0xffffff14)
                    } else {
                        rgba(0xffffff05)
                    })
                    .border_1()
                    .border_color(if is_selected {
                        theme::edge_focus()
                    } else {
                        rgba(0xffffff0c).into()
                    })
                    .when(!is_selected, |el| {
                        el.hover(|s| s.bg(rgba(0xffffff0c)).border_color(theme::edge_strong()))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected_idx = Some(idx);
                        cx.notify();
                    }))
                    .child(icon_el)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::text())
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .whitespace_nowrap()
                                    .child(world.folder),
                            )
                            .child(
                                div()
                                    .text_color(theme::muted())
                                    .text_size(px(theme::SIZE_SM))
                                    .child(format_date(lang, world.modified)),
                            ),
                    )
                    .child(
                        Button::circle(("world-open", idx), "icons/folder.svg", px(15.0), px(32.0))
                            .on_click(move |_, cx| {
                                if let Ok(path) = bridge_open.core.library_item_path(
                                    &inst_open,
                                    LibraryFolder::Saves,
                                    &folder_open,
                                ) {
                                    cx.reveal_path(&path);
                                }
                            }),
                    )
                    .child(
                        Button::circle(("world-del", idx), "icons/close.svg", px(12.0), px(32.0))
                            .danger(armed)
                            .on_click(move |_, cx| {
                                this_del.update(cx, |v, cx| v.trash(folder_del.clone(), cx));
                            }),
                    ),
            );
        }

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .children(rows)
            .into_any_element()
    }
}

fn format_date(lang: Language, epoch_ms: u64) -> String {
    let secs = (epoch_ms / 1000) as i64;
    let days = secs.div_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let months_en = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let months_pl = [
        "sty", "lut", "mar", "kwi", "maj", "cze", "lip", "sie", "wrz", "paź", "lis", "gru",
    ];
    let m = (month.saturating_sub(1) as usize).min(11);
    let mon = if lang == Language::Pl {
        months_pl[m]
    } else {
        months_en[m]
    };
    format!("{day} {mon} {year}")
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year, m as u32, d as u32)
}
