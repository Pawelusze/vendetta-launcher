use crate::app::{DropdownTarget, LauncherApp, OpenDropdown};
use crate::ui::i18n::{compact_number, tr};
use crate::ui::theme;
use crate::ui::widgets::{
    TextInput, TextInputEvent, avatar_badge, circle_button, empty_state, eyebrow, outline_pill,
    primary_pill, segmented_bar, segmented_btn, skeleton_box, skeleton_row, svg_icon,
};
use gpui::{
    AnyElement, AppContext, Context, Entity, Hsla, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, ParentElement, Pixels, SharedString, StatefulInteractiveElement, Styled,
    StyledImage, UniformListScrollHandle, Window, div, img, prelude::FluentBuilder, px, rgba,
    uniform_list,
};
use std::sync::Arc;
use vendetta::core::{Core, PackEntry, ProjectDetails, SearchHit, SearchQuery};

const SORTS: &[(&str, &str)] = &[
    ("relevance", "sort.relevance"),
    ("downloads", "sort.downloads"),
    ("updated", "sort.updated"),
    ("newest", "sort.newest"),
];

pub struct DiscoverState {
    pub search_input: Entity<TextInput>,
    pub sort: String,
    pub category: String,
    pub version: String,
    pub hits: Vec<SearchHit>,
    pub total_hits: u32,
    pub loading: bool,
    pub error: Option<String>,
    pub loaded_once: bool,
    pub generation: u64,
    pub scroll_handle: UniformListScrollHandle,
    pub sheet: Option<SearchHit>,
    pub sheet_details: Option<ProjectDetails>,
    pub sheet_loading: bool,
    pub sheet_version_id: String,
    pub sheet_entries: Vec<PackEntry>,
    pub sheet_entries_loading: bool,
    pub installing_project: Option<String>,
}

impl DiscoverState {
    pub fn new(cx: &mut Context<LauncherApp>) -> Self {
        let search_input = cx.new(|cx| TextInput::new("Search modpacks on Modrinth...", cx).pill().large());
        cx.subscribe(&search_input, |this, _, event, cx| {
            if let TextInputEvent::Change | TextInputEvent::Submit(_) = event {
                this.discover.search(this.core.clone(), 0, cx);
            }
        })
        .detach();

        Self {
            search_input,
            sort: "relevance".to_string(),
            category: String::new(),
            version: String::new(),
            hits: Vec::new(),
            total_hits: 0,
            loading: false,
            error: None,
            loaded_once: false,
            generation: 0,
            scroll_handle: UniformListScrollHandle::new(),
            sheet: None,
            sheet_details: None,
            sheet_loading: false,
            sheet_version_id: String::new(),
            sheet_entries: Vec::new(),
            sheet_entries_loading: false,
            installing_project: None,
        }
    }

    pub fn ensure_loaded(&mut self, core: Option<Arc<Core>>, cx: &mut Context<LauncherApp>) {
        if self.loaded_once || core.is_none() {
            return;
        }
        self.loaded_once = true;
        self.search(core, 0, cx);
    }

    pub fn search(&mut self, core: Option<Arc<Core>>, offset: u32, cx: &mut Context<LauncherApp>) {
        let Some(core) = core else {
            return;
        };
        self.generation += 1;
        let ticket = self.generation;
        self.loading = true;
        self.error = None;
        let text = self.search_input.read(cx).value().trim().to_string();
        let query = SearchQuery {
            text,
            kind: "modpack".to_string(),
            game_version: (!self.version.is_empty()).then(|| self.version.clone()),
            loader: None,
            sort: self.sort.clone(),
            offset,
            category: (!self.category.is_empty()).then(|| self.category.clone()),
            side: None,
        };
        cx.notify();

        cx.spawn(async move |this, cx| {
            let res = core
                .spawn({
                    let c = Arc::clone(&core);
                    async move { c.search_projects(&query).await }
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                if app.discover.generation != ticket {
                    return;
                }
                app.discover.loading = false;
                match res {
                    Ok(Ok(page)) => {
                        for hit in &page.hits {
                            if let Some(url) = hit.featured_gallery.as_ref().or_else(|| hit.gallery.first()) {
                                app.ensure_remote_image(url.clone(), cx);
                            }
                            if let Some(icon) = hit.icon_url.as_ref() {
                                app.ensure_remote_image(icon.clone(), cx);
                            }
                        }
                        if offset == 0 {
                            app.discover.hits = page.hits;
                        } else {
                            app.discover.hits.extend(page.hits);
                        }
                        app.discover.total_hits = page.total_hits;
                        app.discover.error = None;
                    }
                    Ok(Err(err)) => app.discover.error = Some(err.to_string()),
                    Err(err) => app.discover.error = Some(err.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn open_sheet(&mut self, hit: SearchHit, core: Option<Arc<Core>>, cx: &mut Context<LauncherApp>) {
        let project_id = hit.project_id.clone();
        self.sheet = Some(hit);
        self.sheet_details = None;
        self.sheet_loading = true;
        self.sheet_version_id.clear();
        self.sheet_entries.clear();
        self.sheet_entries_loading = false;
        cx.notify();

        let Some(core) = core else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let res = core
                .spawn({
                    let c = Arc::clone(&core);
                    let pid = project_id.clone();
                    async move { c.project_details(&pid).await }
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                if app.discover.sheet.as_ref().map(|h| h.project_id.as_str()) != Some(project_id.as_str()) {
                    return;
                }
                app.discover.sheet_loading = false;
                if let Ok(Ok(details)) = res {
                    let chosen = details
                        .versions
                        .iter()
                        .find(|v| v.version_type == "release")
                        .or_else(|| details.versions.first())
                        .map(|v| v.id.clone())
                        .unwrap_or_default();
                    app.discover.sheet_details = Some(details);
                    app.discover.sheet_version_id = chosen.clone();
                    if !chosen.is_empty() {
                        app.discover.load_pack_entries(chosen, app.core.clone(), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn load_pack_entries(
        &mut self,
        version_id: String,
        core: Option<Arc<Core>>,
        cx: &mut Context<LauncherApp>,
    ) {
        let Some(core) = core else {
            return;
        };
        self.sheet_entries.clear();
        self.sheet_entries_loading = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let res = core
                .spawn({
                    let c = Arc::clone(&core);
                    let vid = version_id.clone();
                    async move { c.pack_contents(&vid).await }
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                if app.discover.sheet_version_id != version_id {
                    return;
                }
                app.discover.sheet_entries_loading = false;
                if let Ok(Ok(entries)) = res {
                    app.discover.sheet_entries = entries;
                }
                cx.notify();
            });
        })
        .detach();
    }
}

pub fn render_discover(
    app: &LauncherApp,
    _window: &mut Window,
    cx: &mut Context<LauncherApp>,
) -> AnyElement {
    let locale = app.locale();
    let hit_count = app.discover.hits.len();
    let has_more = (hit_count as u32) < app.discover.total_hits;
    let loading = app.discover.loading;
    let error = app.discover.error.clone();

    div()
        .flex()
        .flex_col()
        .size_full()
        .items_center()
        .child(
            div()
                .flex()
                .flex_col()
                .w_full()
                .max_w(px(1120.0))
                .flex_1()
                .min_h(px(0.0))
                .px(px(28.0))
                .pb(px(20.0))
                .gap(px(14.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .pt(px(6.0))
                        .child(app.discover.search_input.clone())
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(12.0))
                                .child(segmented_bar().children(SORTS.iter().map(|(val, key)| {
                                    let active = app.discover.sort == *val;
                                    let value = (*val).to_string();
                                    segmented_btn(
                                        SharedString::from(format!("sort-{val}")),
                                        tr(locale, key),
                                        active,
                                        cx.listener(move |this, _, _, cx| {
                                            this.discover.sort = value.clone();
                                            this.discover.search(this.core.clone(), 0, cx);
                                        }),
                                    )
                                })))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child({
                                            let cat_label = if app.discover.category.is_empty() {
                                                "All categories".to_string()
                                            } else {
                                                app.discover.category.replace('-', " ")
                                            };
                                            div()
                                                .id("disc-cat-picker")
                                                .w(px(170.0))
                                                .h(px(36.0))
                                                .px(px(14.0))
                                                .rounded(theme::radius_pill())
                                                .bg(theme::well())
                                                .border_1()
                                                .border_color(theme::edge())
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .text_size(px(13.0))
                                                .text_color(theme::text())
                                                .cursor_pointer()
                                                .hover(|s| s.border_color(theme::edge_strong()))
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(|this, event: &MouseDownEvent, _, cx| {
                                                        this.open_dropdown = Some(OpenDropdown {
                                                            target: DropdownTarget::DiscoverCategory,
                                                            position: event.position,
                                                            width: px(190.0),
                                                        });
                                                        cx.notify();
                                                    }),
                                                )
                                                .child(div().truncate().child(cat_label))
                                                .child(svg_icon("icons/chevron-down.svg", px(12.0), theme::muted()))
                                        })
                                        .child({
                                            let ver_label = if app.discover.version.is_empty() {
                                                tr(locale, "discover.anyVersion").to_string()
                                            } else {
                                                app.discover.version.clone()
                                            };
                                            div()
                                                .id("disc-ver-picker")
                                                .w(px(150.0))
                                                .h(px(36.0))
                                                .px(px(14.0))
                                                .rounded(theme::radius_pill())
                                                .bg(theme::well())
                                                .border_1()
                                                .border_color(theme::edge())
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .text_size(px(13.0))
                                                .text_color(theme::text())
                                                .cursor_pointer()
                                                .hover(|s| s.border_color(theme::edge_strong()))
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(|this, event: &MouseDownEvent, _, cx| {
                                                        this.open_dropdown = Some(OpenDropdown {
                                                            target: DropdownTarget::DiscoverVersion,
                                                            position: event.position,
                                                            width: px(170.0),
                                                        });
                                                        cx.notify();
                                                    }),
                                                )
                                                .child(div().truncate().child(ver_label))
                                                .child(svg_icon("icons/chevron-down.svg", px(12.0), theme::muted()))
                                        }),
                                ),
                        ),
                )
                .child(if let Some(err) = error {
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(12.0))
                        .child(empty_state(tr(locale, "discover.offline"), err))
                        .child(
                            outline_pill("discover-retry", tr(locale, "common.retry"), false)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.discover.search(this.core.clone(), 0, cx);
                                })),
                        )
                        .into_any_element()
                } else if (loading || !app.discover.loaded_once) && hit_count == 0 {
                    div()
                        .flex()
                        .flex_col()
                        .w_full()
                        .children((0..7).map(|_| skeleton_row()))
                        .into_any_element()
                } else if !loading && hit_count == 0 {
                    empty_state(
                        tr(locale, "discover.empty"),
                        "Try a different search query or filter.",
                    )
                    .into_any_element()
                } else {
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h(px(0.0))
                        .child(
                            uniform_list(
                                "discover-list",
                                hit_count,
                                cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                                    let locale = this.locale();
                                    range
                                        .map(|ix| {
                                            let hit = this.discover.hits[ix].clone();
                                            let hit_open = hit.clone();
                                            let hit_install = hit.clone();
                                            let cover_url = hit
                                                .featured_gallery
                                                .as_deref()
                                                .or_else(|| hit.gallery.first().map(String::as_str));
                                            let cover_img = cover_url
                                                .and_then(|u| this.remote_images.get(u))
                                                .cloned();
                                            let icon_img = hit
                                                .icon_url
                                                .as_deref()
                                                .and_then(|u| this.remote_images.get(u))
                                                .cloned();
                                            div()
                                                .id(SharedString::from(format!("hit-{}", hit.project_id)))
                                                .flex()
                                                .items_center()
                                                .gap(px(16.0))
                                                .h(px(104.0))
                                                .px(px(6.0))
                                                .border_b_1()
                                                .border_color(theme::edge())
                                                .cursor_pointer()
                                                .hover(|s| s.bg(theme::raised()))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.discover.open_sheet(
                                                        hit_open.clone(),
                                                        this.core.clone(),
                                                        cx,
                                                    );
                                                }))
                                                .child(render_pack_cover(
                                                    cover_img,
                                                    icon_img.clone(),
                                                    hit.color,
                                                    &hit.title,
                                                    px(140.0),
                                                    px(79.0),
                                                ))
                                                .child(
                                                    div()
                                                        .flex()
                                                        .flex_col()
                                                        .flex_1()
                                                        .min_w(px(0.0))
                                                        .gap(px(4.0))
                                                        .child(
                                                            div()
                                                                .flex()
                                                                .items_center()
                                                                .gap(px(8.0))
                                                                .child(if let Some(icon) = icon_img {
                                                                    div()
                                                                        .w(px(22.0))
                                                                        .h(px(22.0))
                                                                        .rounded(px(5.0))
                                                                        .overflow_hidden()
                                                                        .border_1()
                                                                        .border_color(theme::edge())
                                                                        .child(img(icon).size_full().object_fit(gpui::ObjectFit::Cover))
                                                                        .into_any_element()
                                                                } else {
                                                                    avatar_badge(&hit.title, px(22.0)).into_any_element()
                                                                })
                                                                .child(
                                                                    div()
                                                                        .font_family(theme::FONT_DISPLAY)
                                                                        .text_size(px(15.0))
                                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                        .text_color(theme::text())
                                                                        .truncate()
                                                                        .child(hit.title.clone()),
                                                                )
                                                                .child(
                                                                    div()
                                                                        .text_size(px(12.5))
                                                                        .text_color(theme::muted())
                                                                        .child(hit.author.clone()),
                                                                ),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_size(px(13.0))
                                                                .text_color(theme::soft())
                                                                .truncate()
                                                                .child(hit.description.clone()),
                                                        )
                                                        .child(
                                                            div()
                                                                .font_family(theme::FONT_MONO)
                                                                .text_size(px(11.5))
                                                                .text_color(theme::muted())
                                                                .child(format!(
                                                                    "{} downloads",
                                                                    compact_number(hit.downloads)
                                                                )),
                                                        ),
                                                )
                                                .child(
                                                    primary_pill(
                                                        SharedString::from(format!("hit-install-{}", hit.project_id)),
                                                        tr(locale, "common.install"),
                                                        false,
                                                    )
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.discover.open_sheet(
                                                            hit_install.clone(),
                                                            this.core.clone(),
                                                            cx,
                                                        );
                                                    })),
                                                )
                                                .into_any_element()
                                        })
                                        .collect()
                                }),
                            )
                            .track_scroll(app.discover.scroll_handle.clone())
                            .flex_1()
                            .min_h(px(0.0)),
                        )
                        .when(has_more, |el| {
                            el.child(
                                div()
                                    .flex()
                                    .justify_center()
                                    .pt(px(12.0))
                                    .child(
                                        outline_pill(
                                            "discover-more",
                                            if loading { "Loading..." } else { "Load more" },
                                            false,
                                        )
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            if !this.discover.loading {
                                                let offset = this.discover.hits.len() as u32;
                                                this.discover.search(this.core.clone(), offset, cx);
                                            }
                                        })),
                                    ),
                            )
                        })
                        .into_any_element()
                }),
        )
        .into_any_element()
}

pub fn render_project_sheet(app: &LauncherApp, cx: &mut Context<LauncherApp>) -> AnyElement {
    let Some(hit) = app.discover.sheet.clone() else {
        return div().into_any_element();
    };
    let locale = app.locale();
    let installing = app.discover.installing_project.as_deref() == Some(hit.project_id.as_str());
    let chosen_version = app
        .discover
        .sheet_details
        .as_ref()
        .and_then(|d| {
            d.versions
                .iter()
                .find(|v| v.id == app.discover.sheet_version_id)
        })
        .cloned();
    let project_id = hit.project_id.clone();
    let project_id_open = hit.project_id.clone();
    let version_id = app.discover.sheet_version_id.clone();

    div()
        .id("sheet-backdrop")
        .absolute()
        .inset_0()
        .occlude()
        .pt(px(56.0))
        .pr(px(12.0))
        .pb(px(12.0))
        .flex()
        .justify_end()
        .bg(theme::scrim())
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.discover.sheet = None;
                cx.notify();
            }),
        )
        .child(
            div()
                .id("sheet-panel")
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .w(px(500.0))
                .h_full()
                .rounded(theme::radius_xl())
                .bg(theme::panel_solid())
                .border_1()
                .border_color(theme::edge())
                .flex()
                .flex_col()
                .overflow_hidden()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .p(px(18.0))
                        .border_b_1()
                        .border_color(theme::edge())
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(12.0))
                                .min_w(px(0.0))
                                .child(avatar_badge(&hit.title, px(44.0)))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .min_w(px(0.0))
                                        .child(
                                            div()
                                                .font_family(theme::FONT_DISPLAY)
                                                .text_size(px(17.0))
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(theme::text())
                                                .truncate()
                                                .child(hit.title.clone()),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(12.5))
                                                .text_color(theme::muted())
                                                .child(format!(
                                                    "{} · {} downloads",
                                                    hit.author,
                                                    compact_number(hit.downloads)
                                                )),
                                        ),
                                ),
                        )
                        .child(circle_button("sheet-close", "icons/close.svg", false).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.discover.sheet = None;
                                cx.notify();
                            },
                        ))),
                )
                .child(
                    div()
                        .id("sheet-scroll")
                        .flex_1()
                        .min_h(px(0.0))
                        .overflow_y_scroll()
                        .p(px(18.0))
                        .flex()
                        .flex_col()
                        .gap(px(16.0))
                        .child({
                            let cover_url = hit
                                .featured_gallery
                                .as_deref()
                                .or_else(|| hit.gallery.first().map(String::as_str));
                            let cover_img = cover_url
                                .and_then(|u| app.remote_images.get(u))
                                .cloned();
                            let icon_img = hit
                                .icon_url
                                .as_deref()
                                .and_then(|u| app.remote_images.get(u))
                                .cloned();
                            render_pack_cover(cover_img, icon_img, hit.color, &hit.title, px(452.0), px(220.0))
                        })
                        .child(
                            div()
                                .text_size(px(13.5))
                                .text_color(theme::soft())
                                .child(hit.description.clone()),
                        )
                        .child(if app.discover.sheet_loading {
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(10.0))
                                .child(skeleton_box(px(440.0), px(42.0), theme::radius_m()))
                                .child(skeleton_box(px(440.0), px(42.0), theme::radius_m()))
                                .into_any_element()
                        } else if app.discover.sheet_details.is_some() {
                            let ver_label = chosen_version
                                .as_ref()
                                .map(|v| v.version_number.clone())
                                .unwrap_or_else(|| "Select version".to_string());
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(eyebrow(tr(locale, "sheet.packVersion")))
                                        .child(
                                            div()
                                                .id("sheet-ver-picker")
                                                .w(px(210.0))
                                                .h(px(36.0))
                                                .px(px(14.0))
                                                .rounded(theme::radius_pill())
                                                .bg(theme::well())
                                                .border_1()
                                                .border_color(theme::edge())
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .text_size(px(13.0))
                                                .text_color(theme::text())
                                                .cursor_pointer()
                                                .hover(|s| s.border_color(theme::edge_strong()))
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(|this, event: &MouseDownEvent, _, cx| {
                                                        this.open_dropdown = Some(OpenDropdown {
                                                            target: DropdownTarget::SheetVersion,
                                                            position: event.position,
                                                            width: px(220.0),
                                                        });
                                                        cx.notify();
                                                    }),
                                                )
                                                .child(div().truncate().child(ver_label))
                                                .child(svg_icon(
                                                    "icons/chevron-down.svg",
                                                    px(12.0),
                                                    theme::muted(),
                                                )),
                                        ),
                                )
                                .when_some(chosen_version, |el, ver| {
                                    el.child(
                                        div()
                                            .flex()
                                            .justify_between()
                                            .p(px(12.0))
                                            .rounded(theme::radius_m())
                                            .bg(theme::raised())
                                            .border_1()
                                            .border_color(theme::edge())
                                            .child(
                                                div()
                                                    .text_size(px(12.5))
                                                    .text_color(theme::muted())
                                                    .child(format!(
                                                        "MC: {}",
                                                        ver.game_versions.join(", ")
                                                    )),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(12.5))
                                                    .text_color(theme::text())
                                                    .child(ver.loaders.join(", ")),
                                            ),
                                    )
                                })
                                .into_any_element()
                        } else {
                            div().into_any_element()
                        })
                        .child(if app.discover.sheet_entries_loading {
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(8.0))
                                .child(eyebrow(tr(locale, "sheet.contains")))
                                .children((0..4).map(|_| skeleton_box(px(440.0), px(34.0), theme::radius_s())))
                                .into_any_element()
                        } else if !app.discover.sheet_entries.is_empty() {
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(8.0))
                                .child(eyebrow(format!(
                                    "{} ({})",
                                    tr(locale, "sheet.contains"),
                                    app.discover.sheet_entries.len()
                                )))
                                .children(app.discover.sheet_entries.iter().take(40).map(|entry| {
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(10.0))
                                        .px(px(10.0))
                                        .py(px(7.0))
                                        .rounded(theme::radius_s())
                                        .bg(theme::raised())
                                        .child(avatar_badge(&entry.title, px(22.0)))
                                        .child(
                                            div()
                                                .text_size(px(13.0))
                                                .text_color(theme::text())
                                                .truncate()
                                                .child(entry.title.clone()),
                                        )
                                }))
                                .into_any_element()
                        } else {
                            div().into_any_element()
                        }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .p(px(16.0))
                        .border_t_1()
                        .border_color(theme::edge())
                        .child(
                            outline_pill("sheet-open-modrinth", tr(locale, "sheet.redirect"), false)
                                .on_click(cx.listener(move |this, _, _, _| {
                                    if let Some(core) = &this.core {
                                        let _ = core.open_modrinth_project(&project_id_open);
                                    }
                                })),
                        )
                        .child(
                            primary_pill(
                                "sheet-install",
                                if installing {
                                    tr(locale, "common.installing")
                                } else {
                                    tr(locale, "common.install")
                                },
                                version_id.is_empty() || installing,
                            )
                            .when(!version_id.is_empty() && !installing, |btn| {
                                btn.on_click(cx.listener(move |this, _, _, cx| {
                                    this.install_pack(project_id.clone(), version_id.clone(), cx);
                                }))
                            }),
                        ),
                ),
        )
        .into_any_element()
}

fn render_pack_cover(
    cover: Option<Arc<gpui::RenderImage>>,
    icon: Option<Arc<gpui::RenderImage>>,
    color: Option<u32>,
    title: &str,
    w: Pixels,
    h: Pixels,
) -> AnyElement {
    let tint: Hsla = color
        .map(|rgb| rgba((rgb << 8) | 0x44).into())
        .unwrap_or_else(theme::well);

    div()
        .relative()
        .flex_none()
        .w(w)
        .h(h)
        .rounded(theme::radius_m())
        .overflow_hidden()
        .bg(tint)
        .border_1()
        .border_color(theme::edge())
        .flex()
        .items_center()
        .justify_center()
        .child(if let Some(image) = cover {
            img(image)
                .size_full()
                .object_fit(gpui::ObjectFit::Cover)
                .into_any_element()
        } else if let Some(icon_img) = icon {
            div()
                .w(px(48.0))
                .h(px(48.0))
                .rounded(theme::radius_s())
                .overflow_hidden()
                .border_1()
                .border_color(theme::edge_strong())
                .child(img(icon_img).size_full().object_fit(gpui::ObjectFit::Cover))
                .into_any_element()
        } else {
            avatar_badge(title, px(44.0)).into_any_element()
        })
        .into_any_element()
}
