use std::sync::Arc;
use std::time::Instant;

use cobble_core::game::loader::LoaderKind;
use gpui::{
    AppContext, Context, Entity, Focusable, FontWeight, InteractiveElement, IntoElement,
    MouseButton, ObjectFit, ParentElement, PathPromptOptions, Render, ScrollDelta, ScrollEvent,
    StatefulInteractiveElement, Styled, StyledImage, Window, div, img, linear_color_stop,
    linear_gradient, prelude::FluentBuilder, px, rgba,
};

use crate::anim;
use crate::i18n::format::loader_name;
use crate::i18n::{tr, tr_fmt};
use crate::render::art::background_key_for;
use crate::render::textures::{cached_background_banner, load_background_banner};
use crate::state::instances::InstancesState;
use crate::state::store::AppStore;
use crate::theme;
use crate::ui::button::Button;
use crate::ui::checkbox::checkbox_soft;
use crate::ui::icon::icon;
use crate::ui::label::{LabelColor, eyebrow};
use crate::ui::segmented::{SegmentedOption, SegmentedStyle, SegmentedTrack, segmented};
use crate::ui::select::{SelectChange, SelectOption, SelectStyle, SelectView};
use crate::ui::text_input::{TextInput, TextInputEvent};

const SCRIM_IN_MS: f32 = 140.0;
const CARD_IN_MS: f32 = 170.0;
const BANNER_FADE_MS: f32 = 160.0;
const WHEEL_STEP_MS: u128 = 90;

#[derive(Clone, Copy, PartialEq, Eq)]
enum LoaderChoice {
    Vanilla,
    Fabric,
    Quilt,
    Neoforge,
    Forge,
}

impl LoaderChoice {
    fn kind(self) -> Option<LoaderKind> {
        match self {
            Self::Vanilla => None,
            Self::Fabric => Some(LoaderKind::Fabric),
            Self::Quilt => Some(LoaderKind::Quilt),
            Self::Neoforge => Some(LoaderKind::Neoforge),
            Self::Forge => Some(LoaderKind::Forge),
        }
    }
}

pub struct NewInstanceView {
    name_input: Entity<TextInput>,
    version_select: Entity<SelectView>,
    version: String,
    loader: LoaderChoice,
    loader_track: SegmentedTrack,
    snapshots: bool,
    saving: bool,
    autofocused: bool,
    opened_at: Option<Instant>,
    last_art: &'static str,
    last_banner: Option<Arc<gpui::RenderImage>>,
    loading_art: Option<&'static str>,
    art_changed_at: Option<Instant>,
    last_wheel: Option<Instant>,
}

impl NewInstanceView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let store = AppStore::of(cx);
        let lang = store.lang(cx);
        store.instances.update(cx, |s, cx| s.ensure_catalog(cx));

        let initial_version = store
            .instances
            .read(cx)
            .catalog
            .as_ref()
            .map(|c| c.latest.release.clone())
            .unwrap_or_default();

        let versions = filtered_versions(&store.instances, false, cx);
        let version = if !initial_version.is_empty() && versions.contains(&initial_version) {
            initial_version
        } else {
            versions.first().cloned().unwrap_or(initial_version)
        };

        let placeholder = name_placeholder(lang, &version);
        let name_input = cx.new(|cx| {
            let mut inp = TextInput::new(placeholder, cx);
            inp.bare = true;
            inp.max_len = Some(48);
            inp.custom_height = Some(44.0);
            inp.font_family = theme::FONT_EDITORIAL;
            inp.font_size = 26.0;
            inp.bold = true;
            inp
        });

        let options = version_options(&versions);
        let version_select = cx.new(|cx| {
            let mut sel = SelectView::new(
                "new-version",
                version.clone(),
                options,
                SelectStyle {
                    quiet: true,
                    stepper: true,
                    ..SelectStyle::default()
                },
                cx,
            );
            sel.display = Some(if version.is_empty() {
                "…".into()
            } else {
                version.clone().into()
            });
            sel
        });

        cx.subscribe(&name_input, |this, _, event, cx| match event {
            TextInputEvent::Submit => this.submit(cx),
            TextInputEvent::Escape => this.close(cx),
            _ => {}
        })
        .detach();

        cx.subscribe(&version_select, |this, _, SelectChange(val), cx| {
            this.set_version(val.clone(), cx);
        })
        .detach();

        cx.observe(&store.instances, |this, _, cx| {
            this.sync_versions(cx);
            cx.notify();
        })
        .detach();

        cx.observe(&store.settings, |this, _, cx| {
            this.sync_placeholder(cx);
            cx.notify();
        })
        .detach();

        let art_key = background_key_for(if version.is_empty() { "26.4" } else { &version }, None);
        let initial_banner = cached_background_banner(art_key);
        let loading_art = if initial_banner.is_none() {
            let rt = store.bridge.runtime.clone();
            cx.spawn(async move |this, cx| {
                let loaded = rt
                    .spawn_blocking(move || load_background_banner(art_key))
                    .await
                    .ok()
                    .flatten();
                let _ = this.update(cx, |v, cx| {
                    if v.loading_art == Some(art_key) {
                        v.loading_art = None;
                    }
                    if let Some(img) = loaded {
                        v.last_banner = Some(img);
                        v.art_changed_at = Some(Instant::now());
                        cx.notify();
                    }
                });
            })
            .detach();
            Some(art_key)
        } else {
            None
        };
        let default_loader = store
            .selected_instance(cx)
            .and_then(|inst| inst.loader)
            .map(|l| match l.kind {
                LoaderKind::Fabric => LoaderChoice::Fabric,
                LoaderKind::Quilt => LoaderChoice::Quilt,
                LoaderKind::Neoforge => LoaderChoice::Neoforge,
                LoaderKind::Forge => LoaderChoice::Forge,
            })
            .unwrap_or(LoaderChoice::Vanilla);

        Self {
            name_input,
            version_select,
            version,
            loader: default_loader,
            loader_track: SegmentedTrack::new(),
            snapshots: false,
            saving: false,
            autofocused: false,
            opened_at: None,
            last_art: art_key,
            last_banner: initial_banner,
            loading_art,
            art_changed_at: None,
            last_wheel: None,
        }
    }

    pub fn close_overlays(&mut self, cx: &mut Context<Self>) -> bool {
        self.version_select.update(cx, |s, cx| s.close(cx))
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        AppStore::of(cx).ui.update(cx, |u, cx| {
            u.creating = false;
            cx.notify();
        });
    }

    fn versions(&self, cx: &Context<Self>) -> Vec<String> {
        filtered_versions(&AppStore::of(cx).instances, self.snapshots, cx)
    }

    fn sync_placeholder(&self, cx: &mut Context<Self>) {
        let lang = AppStore::of(cx).lang(cx);
        let ph = name_placeholder(lang, &self.version);
        self.name_input.update(cx, |inp, cx| {
            inp.set_placeholder(ph);
            cx.notify();
        });
    }

    fn sync_versions(&mut self, cx: &mut Context<Self>) {
        let versions = self.versions(cx);
        if let Some(first) = versions.first()
            && !versions.iter().any(|v| v == &self.version)
        {
            self.version = first.clone();
        }
        let opts = version_options(&versions);
        let display = if self.version.is_empty() {
            "…".into()
        } else {
            self.version.clone().into()
        };
        let cur = self.version.clone();
        self.version_select.update(cx, |sel, cx| {
            sel.options = opts;
            sel.value = cur;
            sel.display = Some(display);
            cx.notify();
        });
        self.sync_placeholder(cx);
    }

    fn set_version(&mut self, next: String, cx: &mut Context<Self>) {
        if self.version == next {
            return;
        }
        self.version = next.clone();
        self.version_select.update(cx, |sel, cx| {
            sel.value = next.clone();
            sel.display = Some(if next.is_empty() {
                "…".into()
            } else {
                next.into()
            });
            cx.notify();
        });
        self.sync_placeholder(cx);
        cx.notify();
    }

    fn step(&mut self, delta: isize, cx: &mut Context<Self>) {
        let versions = self.versions(cx);
        if versions.is_empty() {
            return;
        }
        let idx = versions
            .iter()
            .position(|v| v == &self.version)
            .unwrap_or(0) as isize;
        let next_idx = (idx + delta).clamp(0, (versions.len() - 1) as isize) as usize;
        if let Some(next) = versions.get(next_idx).cloned() {
            self.set_version(next, cx);
        }
    }

    fn on_stepper_wheel(
        &mut self,
        event: &ScrollEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        let delta_y = match event.delta {
            ScrollDelta::Pixels(p) => -f32::from(p.y),
            ScrollDelta::Lines(l) => -l.y * 20.0,
        };
        let now = Instant::now();
        if let Some(prev) = self.last_wheel
            && now.duration_since(prev).as_millis() < WHEEL_STEP_MS
        {
            return;
        }
        if delta_y.abs() < 2.0 {
            return;
        }
        self.last_wheel = Some(now);
        self.step(if delta_y > 0.0 { 1 } else { -1 }, cx);
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        if self.saving || self.version.is_empty() {
            return;
        }
        self.saving = true;
        cx.notify();
        let s = AppStore::of(cx);
        let lang = s.lang(cx);
        let raw_name = self.name_input.read(cx).value.trim().to_owned();
        let name = if raw_name.is_empty() {
            tr_fmt(lang, "new.placeholder", &[("version", &self.version)])
        } else {
            raw_name
        };
        let version = self.version.clone();
        let loader = self.loader.kind();
        let this_ent = cx.entity().clone();
        s.instances.update(cx, |insts, cx| {
            insts.create(
                name,
                version,
                loader,
                move |_, cx| {
                    this_ent.update(cx, |v, cx| {
                        v.saving = false;
                        cx.notify();
                    });
                },
                cx,
            );
        });
    }

    fn pick_file(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Minecraft".into()),
        });
        let s = AppStore::of(cx);
        cx.spawn(async move |_this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let valid = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("mrpack") || e.eq_ignore_ascii_case("zip"));
            if !valid {
                return;
            }
            s.instances
                .update(cx, |insts, cx| insts.import_archive(path, cx));
        })
        .detach();
    }
}

fn filtered_versions(
    instances: &Entity<InstancesState>,
    snapshots: bool,
    cx: &gpui::App,
) -> Vec<String> {
    instances
        .read(cx)
        .catalog
        .as_ref()
        .map(|cat| {
            cat.versions
                .iter()
                .filter(|e| snapshots || e.kind == "release")
                .map(|e| e.id.clone())
                .collect()
        })
        .unwrap_or_default()
}

fn version_options(versions: &[String]) -> Vec<SelectOption> {
    versions
        .iter()
        .map(|id| SelectOption::new(id.clone(), id.clone()))
        .collect()
}

fn name_placeholder(lang: crate::i18n::Language, version: &str) -> String {
    if version.is_empty() {
        tr(lang, "new.name").to_owned()
    } else {
        tr_fmt(lang, "new.placeholder", &[("version", version)])
    }
}

impl Render for NewInstanceView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.autofocused {
            self.autofocused = true;
            self.name_input.focus_handle(cx).focus(window, cx);
        }

        let store = AppStore::of(cx);
        let lang = store.lang(cx);
        let versions = self.versions(cx);
        let index = versions.iter().position(|v| v == &self.version);
        let at_newest = index.is_none_or(|i| i == 0);
        let at_oldest = versions.is_empty() || index.is_none_or(|i| i + 1 >= versions.len());

        let art_key = background_key_for(
            if self.version.is_empty() {
                "26.4"
            } else {
                &self.version
            },
            None,
        );
        if art_key != self.last_art {
            self.last_art = art_key;
            self.art_changed_at = Some(Instant::now());
        }

        let mut needs_frame = false;
        let (scrim_alpha, card_alpha, card_offset_y) = if anim::reduced_motion() {
            (1.0, 1.0, 0.0)
        } else {
            let started = *self.opened_at.get_or_insert_with(Instant::now);
            let elapsed_ms = started.elapsed().as_secs_f32() * 1000.0;
            let scrim_p = (elapsed_ms / SCRIM_IN_MS).clamp(0.0, 1.0);
            let card_p = (elapsed_ms / CARD_IN_MS).clamp(0.0, 1.0);
            if card_p < 1.0 {
                needs_frame = true;
            }
            let card_e = anim::EASE_OUT.eval(card_p);
            (anim::EASE_OUT.eval(scrim_p), card_e, 6.0 * (1.0 - card_e))
        };

        let banner_alpha = if anim::reduced_motion() {
            1.0
        } else if let Some(changed_at) = self.art_changed_at {
            let p = (changed_at.elapsed().as_secs_f32() * 1000.0 / BANNER_FADE_MS).clamp(0.0, 1.0);
            if p < 1.0 {
                needs_frame = true;
            } else {
                self.art_changed_at = None;
            }
            anim::EASE_OUT.eval(p)
        } else {
            1.0
        };

        if needs_frame {
            window.request_animation_frame();
            let entity = cx.entity().clone();
            window.on_next_frame(move |_, cx| {
                entity.update(cx, |_, cx| cx.notify());
            });
        }

        let vw = f32::from(window.viewport_size().width);
        let card_w = 528.0_f32.min((vw - 32.0).max(320.0));
        let banner_img = if let Some(img) = cached_background_banner(art_key) {
            self.last_banner = Some(img.clone());
            Some(img)
        } else {
            if self.loading_art != Some(art_key) {
                self.loading_art = Some(art_key);
                let rt = store.bridge.runtime.clone();
                cx.spawn(async move |this, cx| {
                    let loaded = rt
                        .spawn_blocking(move || load_background_banner(art_key))
                        .await
                        .ok()
                        .flatten();
                    let _ = this.update(cx, |v, cx| {
                        if v.loading_art == Some(art_key) {
                            v.loading_art = None;
                        }
                        if let Some(img) = loaded {
                            v.last_banner = Some(img);
                            v.art_changed_at = Some(Instant::now());
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
            self.last_banner.clone()
        };

        let this_ent = cx.entity().clone();
        let loader_seg = segmented(
            "new-loader",
            self.loader_track.clone(),
            self.loader,
            vec![
                SegmentedOption {
                    value: LoaderChoice::Vanilla,
                    label: "Vanilla".into(),
                },
                SegmentedOption {
                    value: LoaderChoice::Fabric,
                    label: loader_name(LoaderKind::Fabric).into(),
                },
                SegmentedOption {
                    value: LoaderChoice::Quilt,
                    label: loader_name(LoaderKind::Quilt).into(),
                },
                SegmentedOption {
                    value: LoaderChoice::Neoforge,
                    label: loader_name(LoaderKind::Neoforge).into(),
                },
                SegmentedOption {
                    value: LoaderChoice::Forge,
                    label: loader_name(LoaderKind::Forge).into(),
                },
            ],
            SegmentedStyle::default(),
            move |next, _, cx| {
                this_ent.update(cx, |v, cx| {
                    v.loader = next;
                    cx.notify();
                });
            },
        );

        let this_snap = cx.entity().clone();
        let snapshots_checked = self.snapshots;
        let snapshots_cb = checkbox_soft(
            "new-snapshots",
            snapshots_checked,
            tr(lang, "new.snapshots"),
            move |_, cx| {
                this_snap.update(cx, |v, cx| {
                    v.snapshots = !v.snapshots;
                    v.sync_versions(cx);
                    cx.notify();
                });
            },
        );

        let this_submit = cx.entity().clone();
        let submit_disabled = self.saving || self.version.is_empty();
        let submit_label = if self.saving {
            tr(lang, "new.creating")
        } else {
            tr(lang, "new.create")
        };

        let ui_discover = store.ui;
        let this_import = cx.entity().clone();

        let banner = div()
            .relative()
            .w_full()
            .h(px(148.0))
            .overflow_hidden()
            .bg(theme::bg())
            .when_some(banner_img, |el, image| {
                el.child(
                    div()
                        .absolute()
                        .inset_0()
                        .opacity(banner_alpha)
                        .child(img(image).size_full().object_fit(ObjectFit::Cover)),
                )
            })
            // 4-stop vertical vignette matching NewInstance.svelte .banner::after
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .flex_col()
                    .child(div().w_full().h(px(148.0 * 0.42)).bg(linear_gradient(
                        180.0,
                        linear_color_stop(rgba(0x03000014), 0.0),
                        linear_color_stop(rgba(0x0300006b), 1.0),
                    )))
                    .child(div().w_full().h(px(148.0 * 0.36)).bg(linear_gradient(
                        180.0,
                        linear_color_stop(rgba(0x0300006b), 0.0),
                        linear_color_stop(rgba(0x030000e0), 1.0),
                    )))
                    .child(div().w_full().flex_1().bg(linear_gradient(
                        180.0,
                        linear_color_stop(rgba(0x030000e0), 0.0),
                        linear_color_stop(theme::bg(), 1.0),
                    ))),
            )
            .child(
                div()
                    .id("new-instance-close")
                    .absolute()
                    .top(px(14.0))
                    .right(px(14.0))
                    .size(px(32.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(theme::r_pill())
                    .bg(rgba(0x0806078c))
                    .border_1()
                    .border_color(theme::edge())
                    .text_color(theme::soft())
                    .hover(|s| s.bg(theme::raised_hover()).text_color(theme::text()))
                    .on_click(cx.listener(|this, _, _, cx| this.close(cx)))
                    .child(icon("icons/close.svg", px(15.0))),
            )
            .child(
                div()
                    .absolute()
                    .left(px(22.0))
                    .right(px(22.0))
                    .bottom(px(10.0))
                    .h(px(44.0))
                    .child(self.name_input.clone()),
            );

        let arrow_newer = div()
            .id("new-ver-newer")
            .size(px(28.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(theme::r_pill())
            .text_color(theme::muted())
            .when(at_newest, |el| el.opacity(0.25))
            .when(!at_newest, |el| {
                el.hover(|s| s.bg(theme::raised_hover()).text_color(theme::text()))
                    .on_click(cx.listener(|this, _, _, cx| this.step(-1, cx)))
            })
            .child(icon("icons/chevron-left.svg", px(12.0)));

        let arrow_older = div()
            .id("new-ver-older")
            .size(px(28.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(theme::r_pill())
            .text_color(theme::muted())
            .when(at_oldest, |el| el.opacity(0.25))
            .when(!at_oldest, |el| {
                el.hover(|s| s.bg(theme::raised_hover()).text_color(theme::text()))
                    .on_click(cx.listener(|this, _, _, cx| this.step(1, cx)))
            })
            .child(icon("icons/chevron-right.svg", px(12.0)));

        let content = div()
            .flex()
            .flex_col()
            .gap(px(18.0))
            .pt(px(14.0))
            .px(px(22.0))
            .pb(px(20.0))
            .bg(theme::bg())
            // Version row
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(div().w(px(72.0)).flex_none().opacity(0.55).child(eyebrow(
                        tr(lang, "new.version"),
                        LabelColor::Default,
                        false,
                    )))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .id("new-version-stepper")
                                    .flex()
                                    .items_center()
                                    .gap(px(2.0))
                                    .h(px(36.0))
                                    .px(px(4.0))
                                    .rounded(theme::r_pill())
                                    .bg(theme::raised())
                                    .border_1()
                                    .border_color(theme::edge())
                                    .on_scroll(cx.listener(Self::on_stepper_wheel))
                                    .child(arrow_newer)
                                    .child(self.version_select.clone())
                                    .child(arrow_older),
                            )
                            .child(div().flex_none().flex().items_center().child(snapshots_cb)),
                    ),
            )
            // Loader row
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(div().w(px(72.0)).flex_none().opacity(0.55).child(eyebrow(
                        tr(lang, "new.loader"),
                        LabelColor::Default,
                        false,
                    )))
                    .child(div().flex_1().min_w_0().flex().child(loader_seg)),
            )
            // Actions footer
            .child(
                div()
                    .mt(px(4.0))
                    .pt(px(16.0))
                    .border_t_1()
                    .border_color(theme::edge())
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .h(px(36.))
                            .rounded(theme::r_s())
                            .border_1()
                            .border_color(theme::edge())
                            .bg(theme::raised())
                            .overflow_hidden()
                            .child(pack_action(
                                "new-alt-pack",
                                tr(lang, "new.pack"),
                                "icons/download.svg",
                                move |_, cx| {
                                    ui_discover.update(cx, |u, cx| {
                                        u.discover();
                                        cx.notify();
                                    });
                                },
                            ))
                            .child(div().w(px(1.)).h(px(18.)).bg(theme::edge_strong()))
                            .child(pack_action(
                                "new-alt-import",
                                tr(lang, "new.import"),
                                "icons/folder.svg",
                                move |_, cx| {
                                    this_import.update(cx, |v, cx| v.pick_file(cx));
                                },
                            )),
                    )
                    .child(
                        div().min_w(px(108.0)).flex().justify_end().child(
                            Button::primary("new-submit", submit_label)
                                .disabled(submit_disabled)
                                .on_click(move |_, cx| {
                                    this_submit.update(cx, |v, cx| v.submit(cx));
                                }),
                        ),
                    ),
            );

        let card = div()
            .id("new-instance-card")
            .relative()
            .top(px(card_offset_y))
            .opacity(card_alpha)
            .w(px(card_w))
            .overflow_hidden()
            .rounded(theme::r_xl())
            .bg(theme::bg())
            .border_1()
            .border_color(theme::edge())
            .shadow(vec![theme::drop_shadow(24.0, 64.0, rgba(0x00000099))])
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(banner)
            .child(content);

        div()
            .id("new-instance-backdrop")
            .occlude()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme::scrim().opacity(scrim_alpha))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.close(cx);
                }),
            )
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .child(card)
    }
}

fn pack_action(
    id: &'static str,
    label: &'static str,
    asset: &'static str,
    on_click: impl Fn(&mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .h_full()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(7.))
        .px(px(11.))
        .text_size(px(theme::SIZE_SM))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme::soft())
        .whitespace_nowrap()
        .hover(|s| s.bg(theme::raised_hover()).text_color(theme::text()))
        .on_click(move |_, w, cx| on_click(w, cx))
        .child(icon(asset, px(14.)))
        .child(label)
}
