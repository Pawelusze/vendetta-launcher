use cobble_core::game::install::{self, LwjglVersions};
use cobble_core::game::loader::{self, Loader, LoaderKind};
use cobble_core::instances::Instance;
use gpui::{
    AppContext, Context, Entity, FontWeight, IntoElement, ParentElement, Render, Styled, Window,
    div, prelude::FluentBuilder, px,
};

use crate::i18n::format::loader_name;
use crate::i18n::{tr, tr_fmt};
use crate::state::instances::InstancesState;
use crate::state::store::AppStore;
use crate::theme;
use crate::ui::button::Button;
use crate::ui::select::{SelectChange, SelectOption, SelectStyle, SelectView};

const VANILLA: &str = "vanilla";
const AUTO: &str = "";

pub struct InstanceVersionsView {
    instance_id: String,
    game: String,
    kind: Option<LoaderKind>,
    loader_version: String,
    lwjgl: String,
    loader_options: Vec<String>,
    lwjgl_info: Option<LwjglVersions>,
    checking: bool,
    unreachable: bool,
    applying: bool,
    ticket: u64,
    game_select: Entity<SelectView>,
    kind_select: Entity<SelectView>,
    loader_select: Entity<SelectView>,
    lwjgl_select: Entity<SelectView>,
}

impl InstanceVersionsView {
    pub fn new(instance: &Instance, cx: &mut Context<Self>) -> Self {
        let store = AppStore::of(cx);
        store.instances.update(cx, |s, cx| s.ensure_catalog(cx));

        let game = instance.game_version.clone();
        let kind = instance.loader.as_ref().map(|l| l.kind);
        let loader_version = instance
            .loader
            .as_ref()
            .map(|l| l.version.clone())
            .unwrap_or_default();
        let lwjgl = instance.lwjgl.clone().unwrap_or_default();

        let game_opts = build_game_options(&store.instances, &game, cx);
        let kind_opts = build_kind_options();

        let game_select = cx.new(|cx| {
            SelectView::new(
                "ver-game",
                game.clone(),
                game_opts,
                SelectStyle::default(),
                cx,
            )
        });
        let kind_select = cx.new(|cx| {
            SelectView::new(
                "ver-kind",
                kind_to_str(kind),
                kind_opts,
                SelectStyle::default(),
                cx,
            )
        });
        let loader_select = cx.new(|cx| {
            SelectView::new(
                "ver-loader",
                loader_version.clone(),
                Vec::new(),
                SelectStyle::default(),
                cx,
            )
        });
        let lwjgl_select = cx.new(|cx| {
            SelectView::new(
                "ver-lwjgl",
                lwjgl.clone(),
                Vec::new(),
                SelectStyle::default(),
                cx,
            )
        });

        cx.subscribe(&game_select, |this, _, SelectChange(val), cx| {
            this.game = val.clone();
            this.check_target(cx);
        })
        .detach();
        cx.subscribe(&kind_select, |this, _, SelectChange(val), cx| {
            this.kind = str_to_kind(val);
            this.check_target(cx);
        })
        .detach();
        cx.subscribe(&loader_select, |this, _, SelectChange(val), cx| {
            this.loader_version = val.clone();
            cx.notify();
        })
        .detach();
        cx.subscribe(&lwjgl_select, |this, _, SelectChange(val), cx| {
            this.lwjgl = val.clone();
            cx.notify();
        })
        .detach();

        cx.observe(&store.instances, |this, instances, cx| {
            if let Some(inst) = this.current_instance(cx) {
                let opts = build_game_options(&instances, &inst.game_version, cx);
                this.game_select.update(cx, |s, cx| s.set_options(opts, cx));
            }
            cx.notify();
        })
        .detach();

        let mut view = Self {
            instance_id: instance.id.clone(),
            game,
            kind,
            loader_version,
            lwjgl,
            loader_options: Vec::new(),
            lwjgl_info: None,
            checking: false,
            unreachable: false,
            applying: false,
            ticket: 0,
            game_select,
            kind_select,
            loader_select,
            lwjgl_select,
        };
        view.check_target(cx);
        view
    }

    pub fn close_overlays(&mut self, cx: &mut Context<Self>) -> bool {
        self.game_select.update(cx, |s, cx| s.close(cx))
            || self.kind_select.update(cx, |s, cx| s.close(cx))
            || self.loader_select.update(cx, |s, cx| s.close(cx))
            || self.lwjgl_select.update(cx, |s, cx| s.close(cx))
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

    fn check_target(&mut self, cx: &mut Context<Self>) {
        self.ticket += 1;
        let current = self.ticket;
        self.checking = true;
        let target_game = self.game.clone();
        let target_loader = self.kind;
        let bridge = AppStore::of(cx).bridge;

        cx.spawn(async move |this, cx| {
            let core = bridge.core.clone();
            let res = bridge
                .runtime
                .spawn(async move {
                    let avail_fut = async {
                        match target_loader {
                            Some(k) => loader::versions(&core.http, k, &target_game).await.ok(),
                            None => Some(Vec::new()),
                        }
                    };
                    let lwjgl_fut = async {
                        install::lwjgl_versions(&core.http, &core.paths, &target_game)
                            .await
                            .ok()
                    };
                    tokio::join!(avail_fut, lwjgl_fut)
                })
                .await;

            let Ok((available, libraries)) = res else {
                return;
            };

            let _ = this.update(cx, |view, cx| {
                if view.ticket != current {
                    return;
                }
                let inst = view.current_instance(cx);
                let installed = inst.as_ref().and_then(|i| i.loader.clone());
                let same = inst.as_ref().is_some_and(|i| {
                    view.game == i.game_version && view.kind == i.loader.as_ref().map(|l| l.kind)
                });
                let unreachable = available.is_none();
                let mut listed = available.unwrap_or_default();
                if same
                    && let Some(ref cur) = installed
                    && !listed.contains(&cur.version)
                {
                    listed.insert(0, cur.version.clone());
                }
                view.unreachable = unreachable;
                view.loader_options = listed;
                if !view.loader_options.contains(&view.loader_version) {
                    view.loader_version = view.loader_options.first().cloned().unwrap_or_default();
                }
                let loader_opts: Vec<SelectOption> = view
                    .loader_options
                    .iter()
                    .map(|v| SelectOption::new(v.clone(), v.clone()))
                    .collect();
                let lv = view.loader_version.clone();
                view.loader_select.update(cx, |s, cx| {
                    s.set_options(loader_opts, cx);
                    s.set_value(lv, cx);
                });

                view.lwjgl_info = libraries.clone();
                if view.lwjgl != AUTO
                    && !libraries
                        .as_ref()
                        .is_some_and(|l| l.options.contains(&view.lwjgl))
                {
                    view.lwjgl = AUTO.to_owned();
                }
                let lang = AppStore::of(cx).lang(cx);
                let mut lw_opts = Vec::new();
                if let Some(ref info) = view.lwjgl_info {
                    let def_str = info.default.as_deref().unwrap_or("");
                    lw_opts.push(SelectOption::new(
                        AUTO,
                        tr_fmt(lang, "versions.default", &[("version", def_str)]),
                    ));
                    for opt in &info.options {
                        if Some(opt.as_str()) != info.default.as_deref() {
                            lw_opts.push(SelectOption::new(opt.clone(), opt.clone()));
                        }
                    }
                }
                let lw = view.lwjgl.clone();
                view.lwjgl_select.update(cx, |s, cx| {
                    s.set_options(lw_opts, cx);
                    s.set_value(lw, cx);
                });

                view.checking = false;
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn apply(&mut self, cx: &mut Context<Self>) {
        self.applying = true;
        cx.notify();
        let store = AppStore::of(cx);
        let loader = self.kind.map(|k| Loader {
            kind: k,
            version: self.loader_version.clone(),
        });
        let lwjgl = (!self.lwjgl.is_empty()).then(|| self.lwjgl.clone());
        let id = self.instance_id.clone();
        let game = self.game.clone();
        let this_ent = cx.entity().clone();
        store.instances.update(cx, |s, cx| {
            s.change_versions(
                id,
                game,
                loader,
                lwjgl,
                move |_, cx| {
                    this_ent.update(cx, |v, cx| {
                        v.applying = false;
                        cx.notify();
                    });
                },
                cx,
            );
        });
    }
}

impl Render for InstanceVersionsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(instance) = self.current_instance(cx) else {
            return div().into_any_element();
        };
        let store = AppStore::of(cx);
        let lang = store.lang(cx);
        let busy = store.instances.read(cx).is_busy(&instance.id);
        let missing_loader = self.kind.is_some()
            && self.loader_options.is_empty()
            && !self.checking
            && !self.unreachable;
        let dirty = self.game != instance.game_version
            || self.kind != instance.loader.as_ref().map(|l| l.kind)
            || (self.kind.is_some()
                && Some(self.loader_version.as_str())
                    != instance.loader.as_ref().map(|l| l.version.as_str()))
            || self.lwjgl != instance.lwjgl.as_deref().unwrap_or(AUTO);

        let older = store
            .instances
            .read(cx)
            .catalog
            .as_ref()
            .is_some_and(|cat| {
                let target_i = cat.versions.iter().position(|v| v.id == self.game);
                let cur_i = cat
                    .versions
                    .iter()
                    .position(|v| v.id == instance.game_version);
                matches!((target_i, cur_i), (Some(t), Some(c)) if t > c)
            });

        let lwjgl_default = self.lwjgl_info.as_ref().and_then(|l| l.default.clone());
        let lwjgl_many = self.lwjgl_select.read(cx).options.len() > 1;
        let this_apply = cx.entity().clone();

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(version_row(
                "Minecraft",
                self.game_select.clone().into_any_element(),
            ))
            .child(version_row(
                tr(lang, "versions.loader"),
                self.kind_select.clone().into_any_element(),
            ))
            .when(
                self.kind.is_some() && !self.loader_options.is_empty(),
                |el| {
                    el.child(version_row(
                        tr(lang, "versions.loaderVersion"),
                        self.loader_select.clone().into_any_element(),
                    ))
                },
            )
            .when_some(lwjgl_default, |el, def| {
                let right = if lwjgl_many {
                    self.lwjgl_select.clone().into_any_element()
                } else {
                    div()
                        .pr(px(6.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme::text())
                        .child(def)
                        .into_any_element()
                };
                el.child(version_row("LWJGL", right))
            })
            .child(
                div()
                    .mt(px(6.0))
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .when(!self.checking && missing_loader, |el| {
                        el.when_some(self.kind, |s, k| {
                            s.child(
                                div()
                                    .text_size(px(theme::SIZE_MD))
                                    .text_color(theme::soft())
                                    .child(tr_fmt(
                                        lang,
                                        "versions.noLoader",
                                        &[
                                            ("loader", loader_name(k)),
                                            ("version", self.game.as_str()),
                                        ],
                                    )),
                            )
                        })
                    })
                    .when(older && dirty, |el| {
                        el.child(
                            div()
                                .text_size(px(theme::SIZE_MD))
                                .text_color(theme::muted())
                                .child(tr(lang, "versions.older")),
                        )
                    }),
            )
            .when(dirty, |el| {
                let label = if self.applying {
                    tr(lang, "versions.applying").to_owned()
                } else {
                    tr_fmt(lang, "versions.apply", &[("version", self.game.as_str())])
                };
                el.child(
                    div().mt(px(12.0)).flex().child(
                        Button::primary("ver-apply", label)
                            .disabled(
                                busy || self.applying
                                    || self.checking
                                    || missing_loader
                                    || self.unreachable,
                            )
                            .on_click(move |_, cx| {
                                this_apply.update(cx, |v, cx| v.apply(cx));
                            }),
                    ),
                )
            })
            .into_any_element()
    }
}

fn version_row(label: &str, right: gpui::AnyElement) -> impl IntoElement {
    div()
        .w_full()
        .min_h(px(40.0))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(
            div()
                .text_color(theme::muted())
                .font_weight(FontWeight::MEDIUM)
                .child(label.to_owned()),
        )
        .child(div().w(px(210.0)).flex().justify_end().child(right))
}

fn build_game_options(
    instances: &Entity<InstancesState>,
    current: &str,
    cx: &gpui::App,
) -> Vec<SelectOption> {
    let Some(ref cat) = instances.read(cx).catalog else {
        return vec![SelectOption::new(current, current.to_owned())];
    };
    cat.versions
        .iter()
        .filter(|v| v.kind == "release" || v.id == current)
        .map(|v| SelectOption::new(v.id.clone(), v.id.clone()))
        .collect()
}

fn build_kind_options() -> Vec<SelectOption> {
    vec![
        SelectOption::new(VANILLA, "Vanilla"),
        SelectOption::new("fabric", "Fabric"),
        SelectOption::new("quilt", "Quilt"),
        SelectOption::new("neoforge", "NeoForge"),
        SelectOption::new("forge", "Forge"),
    ]
}

fn kind_to_str(kind: Option<LoaderKind>) -> &'static str {
    match kind {
        None => VANILLA,
        Some(LoaderKind::Fabric) => "fabric",
        Some(LoaderKind::Quilt) => "quilt",
        Some(LoaderKind::Neoforge) => "neoforge",
        Some(LoaderKind::Forge) => "forge",
    }
}

fn str_to_kind(s: &str) -> Option<LoaderKind> {
    match s {
        "fabric" => Some(LoaderKind::Fabric),
        "quilt" => Some(LoaderKind::Quilt),
        "neoforge" => Some(LoaderKind::Neoforge),
        "forge" => Some(LoaderKind::Forge),
        _ => None,
    }
}
