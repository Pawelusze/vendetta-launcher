pub mod window_state;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use cobble_core::events::CoreEvent;
use cobble_core::instances::library::DroppedFile;
use futures::StreamExt;
use futures::channel::mpsc::UnboundedReceiver;
use gpui::{
    App, AppContext, Context, DragMoveEvent, Entity, ExternalPaths, FocusHandle, Focusable, Hsla,
    InteractiveElement, IntoElement, KeyDownEvent, MouseMoveEvent, ParentElement, Render, Styled,
    Window, div, px,
};

use crate::features::accounts::profile_menu::ProfileMenuView;
use crate::features::console::window as console_window;
use crate::features::dialogs::crash_report::CrashDialogView;
use crate::features::dialogs::duplicate::DuplicateDialogView;
use crate::features::dialogs::incompatible::IncompatibleDialogView;
use crate::features::dialogs::new_instance::NewInstanceView;
use crate::features::discover::view::DiscoverView;
use crate::features::home::stage::{StageView, StartupScene};
use crate::features::settings::panel::SettingsPanelView;
use crate::features::settings::setup::SetupView;
use crate::features::shell::drop_overlay::{DropCounts, render_drop_overlay};
use crate::features::shell::navbar::render_navbar;
use crate::features::shell::notice_line::{execute_undo_payload, render_notice_line};
use crate::features::shell::window_controls::resize_edges;
use crate::i18n::{tr, tr_fmt};
use crate::macos;
use crate::render::art::{DEFAULT_BACKGROUND, background_key_for};
use crate::render::surface::{GlassFrameBus, glass_backdrop};
use crate::render::tint::{fallback_tint, tint_for_art};
use crate::runtime::CoreBridge;
use crate::state::accounts::AccountsState;
use crate::state::console::{ConsoleState, OpenConsole};
use crate::state::content::ContentState;
use crate::state::instances::InstancesState;
use crate::state::notices::NoticeState;
use crate::state::settings::SettingsState;
use crate::state::store::AppStore;
use crate::state::ui::{UiState, View};
use crate::theme;
use crate::ui::segmented::SegmentedTrack;

pub struct LauncherApp {
    pub bridge: Arc<CoreBridge>,
    pub ui: Entity<UiState>,
    pub settings: Entity<SettingsState>,
    pub instances: Entity<InstancesState>,
    pub content: Entity<ContentState>,
    pub notices: Entity<NoticeState>,
    profile_menu: Entity<ProfileMenuView>,
    stage: Entity<StageView>,
    discover: Option<Entity<DiscoverView>>,
    new_instance: Option<Entity<NewInstanceView>>,
    settings_panel: Option<Entity<SettingsPanelView>>,
    incompatible_dialog: Option<Entity<IncompatibleDialogView>>,
    crash_dialog: Option<Entity<CrashDialogView>>,
    duplicate_dialog: Option<(String, Entity<DuplicateDialogView>)>,
    setup: Option<Entity<SetupView>>,
    last_view: View,
    focus_handle: FocusHandle,
    glass: GlassFrameBus,
    nav_track: SegmentedTrack,
    dragging: bool,
    drop_counts: DropCounts,
    drop_tint: Hsla,
    drop_opened_at: Instant,
    drop_ticket: u64,
}

impl LauncherApp {
    pub fn new(
        bridge: Arc<CoreBridge>,
        events: UnboundedReceiver<CoreEvent>,
        startup_scene: StartupScene,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        macos::force_dark_appearance(window);

        let initial_settings = bridge.core.settings.get();
        let snapshot = bridge.core.snapshot();
        let initial_art = snapshot
            .selected_instance
            .as_deref()
            .and_then(|id| snapshot.instances.iter().find(|i| i.id == id))
            .or_else(|| snapshot.instances.first())
            .map(|inst| background_key_for(&inst.game_version, inst.background.as_deref()))
            .unwrap_or(DEFAULT_BACKGROUND);

        let ui = cx.new(|_| UiState::default());
        let settings = cx.new(|_| SettingsState::new(initial_settings));
        let accounts = cx.new(|_| AccountsState::new(snapshot.accounts));
        let instances = cx.new(|_| {
            InstancesState::new(
                snapshot.instances,
                snapshot.selected_instance,
                snapshot.tasks,
            )
        });
        let content = cx.new(|_| ContentState::default());
        let notices = cx.new(|_| NoticeState::default());
        let console = cx.new(|_| ConsoleState::default());
        let glass = GlassFrameBus::new(initial_art, 1.14, true);

        cx.set_global(AppStore {
            bridge: bridge.clone(),
            ui: ui.clone(),
            settings: settings.clone(),
            accounts: accounts.clone(),
            instances: instances.clone(),
            content: content.clone(),
            notices: notices.clone(),
            console: console.clone(),
            glass: glass.clone(),
        });

        let profile_menu = cx.new(ProfileMenuView::new);
        let stage = cx.new(|cx| StageView::new(startup_scene, cx));

        let active_acc = accounts.read(cx).active().cloned();
        if let Some(acc) = active_acc {
            accounts.update(cx, |state, cx| state.ensure_avatar(&acc, cx));
        }

        instances.update(cx, |s, cx| s.ensure_catalog(cx));

        cx.observe(&ui, |_, _, cx| cx.notify()).detach();
        cx.observe(&settings, |_, _, cx| cx.notify()).detach();
        cx.observe(&accounts, |_, _, cx| cx.notify()).detach();
        cx.observe(&instances, |_, _, cx| cx.notify()).detach();
        cx.observe(&content, |_, _, cx| cx.notify()).detach();
        cx.observe(&notices, |_, _, cx| cx.notify()).detach();
        cx.observe(&stage, |_, _, cx| cx.notify()).detach();

        cx.subscribe(&console, |_, _, request: &OpenConsole, cx| {
            console_window::open(request, cx);
        })
        .detach();

        cx.observe_window_bounds(window, |_, window, _| {
            window_state::save_main_window_bounds(window.bounds(), window.is_maximized());
        })
        .detach();

        cx.observe(&accounts, move |_, accounts, cx| {
            if accounts.read(cx).active().is_some() {
                let store = AppStore::of(cx);
                let pending = store.ui.update(cx, |u, cx| {
                    let id = u.pending_play_after_sign_in.take();
                    if id.is_some() {
                        u.profiles_open = false;
                        cx.notify();
                    }
                    id
                });
                if let Some(id) = pending {
                    let started = store
                        .instances
                        .update(cx, |insts, cx| insts.play(id.clone(), cx));
                    if started && store.settings.read(cx).current.open_console {
                        store.open_console(id, cx);
                    }
                }
            }
            cx.notify();
        })
        .detach();

        window.on_window_should_close(cx, move |_, cx| {
            console_window::close(cx);
            true
        });

        let main_window = window.window_handle();
        let settings_ev = settings.clone();
        let instances_ev = instances.clone();
        let content_ev = content.clone();
        let console_ev = console.clone();
        cx.spawn(async move |_this, cx| {
            let mut rx = events;
            while let Some(event) = rx.next().await {
                match event {
                    CoreEvent::SettingsChanged(next) => {
                        settings_ev.update(cx, |state, cx| {
                            state.replace(next);
                            cx.notify();
                        });
                    }
                    CoreEvent::TaskState { instance, state } => {
                        instances_ev.update(cx, |insts, cx| {
                            insts.update_task(instance, state, cx);
                            cx.notify();
                        });
                    }
                    CoreEvent::ContentProgress {
                        project_id,
                        done,
                        total,
                    } => {
                        content_ev.update(cx, |c, cx| {
                            c.report_progress(project_id, done, total, cx);
                        });
                    }
                    CoreEvent::ConsoleLines { instance, lines } => {
                        console_ev.update(cx, |c, cx| {
                            c.append_lines(&instance, lines, cx);
                        });
                    }
                    CoreEvent::ConsoleTarget { instance } => {
                        console_ev.update(cx, |c, cx| {
                            c.load(instance, cx);
                        });
                    }
                    CoreEvent::MinimizeLauncher => {
                        let _ = main_window.update(cx, |_, window, _| {
                            window.minimize_window();
                        });
                    }
                    CoreEvent::RestoreLauncher => {
                        let _ = main_window.update(cx, |_, window, _| {
                            macos::restore_window(window);
                        });
                    }
                }
            }
        })
        .detach();

        // Warm up Modrinth TLS/HTTP2, categories, and default Modpacks + Mods pages in the background
        // after first paint so opening Modpacks or Manage -> Browse is instant.
        let warm_bridge = bridge.clone();
        let warm_inst = instances
            .read(cx)
            .selected()
            .map(|i| (i.game_version.clone(), i.loader.as_ref().map(|l| l.kind)));
        bridge.runtime.spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(350)).await;
            let http = warm_bridge.core.http.clone();
            let modpacks_q = cobble_core::catalog::SearchQuery {
                text: String::new(),
                kind: cobble_core::catalog::ProjectKind::Modpack,
                game_version: None,
                loader: None,
                sort: cobble_core::catalog::SearchSort::Relevance,
                offset: 0,
                category: None,
                side: None,
            };
            let mods_q = warm_inst.and_then(|(ver, loader)| {
                loader.map(|l| cobble_core::catalog::SearchQuery {
                    text: String::new(),
                    kind: cobble_core::catalog::ProjectKind::Mod,
                    game_version: Some(ver),
                    loader: Some(l),
                    sort: cobble_core::catalog::SearchSort::Relevance,
                    offset: 0,
                    category: None,
                    side: None,
                })
            });
            let mods_fut = async {
                match mods_q {
                    Some(q) => cobble_core::catalog::search(&http, &q).await.ok(),
                    None => None,
                }
            };
            let (_, modpacks_res, mods_res) = tokio::join!(
                cobble_core::catalog::categories(&http),
                cobble_core::catalog::search(&http, &modpacks_q),
                mods_fut,
            );
            if let Ok(page) = modpacks_res {
                let slice = &page.hits[..page.hits.len().min(12)];
                crate::render::textures::prefetch_hits_media(
                    &warm_bridge.runtime,
                    warm_bridge.core.clone(),
                    slice,
                    2,
                );
            }
            if let Some(page) = mods_res {
                let slice = &page.hits[..page.hits.len().min(12)];
                crate::render::textures::prefetch_hits_media(
                    &warm_bridge.runtime,
                    warm_bridge.core.clone(),
                    slice,
                    0,
                );
            }
        });

        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);

        Self {
            bridge,
            ui,
            settings,
            instances,
            content,
            notices,
            profile_menu,
            stage,
            discover: None,
            new_instance: None,
            settings_panel: None,
            incompatible_dialog: None,
            crash_dialog: None,
            duplicate_dialog: None,
            setup: None,
            last_view: View::Home,
            focus_handle,
            glass,
            nav_track: SegmentedTrack::new(),
            dragging: false,
            drop_counts: DropCounts::default(),
            drop_tint: fallback_tint(),
            drop_opened_at: Instant::now(),
            drop_ticket: 0,
        }
    }

    fn current_art(&self, cx: &App) -> &'static str {
        self.instances
            .read(cx)
            .selected()
            .map(|inst| background_key_for(&inst.game_version, inst.background.as_deref()))
            .unwrap_or(DEFAULT_BACKGROUND)
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.settings.read(cx).current.setup_done {
            return;
        }
        let view = self.ui.read(cx).view;
        if event.keystroke.key == "escape" {
            if self.ui.read(cx).duplicating.is_some() {
                self.ui.update(cx, |u, cx| {
                    u.duplicating = None;
                    cx.notify();
                });
                cx.stop_propagation();
                return;
            }
            if self.ui.read(cx).incompatible.is_some() {
                self.ui.update(cx, |u, cx| {
                    u.incompatible = None;
                    cx.notify();
                });
                cx.stop_propagation();
                return;
            }
            if self.ui.read(cx).crash.is_some() {
                self.ui.update(cx, |u, cx| {
                    u.crash = None;
                    cx.notify();
                });
                cx.stop_propagation();
                return;
            }
            if let Some(ref sp) = self.settings_panel {
                if sp.update(cx, |p, cx| p.close_overlays(cx)) {
                    cx.stop_propagation();
                    return;
                }
                self.ui.update(cx, |u, cx| {
                    u.settings_open = false;
                    cx.notify();
                });
                cx.stop_propagation();
                return;
            }
            if let Some(ref ni) = self.new_instance {
                if ni.update(cx, |v, cx| v.close_overlays(cx)) {
                    cx.stop_propagation();
                    return;
                }
                self.ui.update(cx, |u, cx| {
                    u.creating = false;
                    cx.notify();
                });
                cx.stop_propagation();
                return;
            }
            if self.profile_menu.update(cx, |p, cx| p.close_overlays(cx)) {
                cx.stop_propagation();
                return;
            }
            if self.ui.read(cx).profiles_open {
                self.ui.update(cx, |u, cx| {
                    u.profiles_open = false;
                    cx.notify();
                });
                cx.stop_propagation();
                return;
            }
            if view == View::Discover
                && let Some(ref discover) = self.discover
                && discover.update(cx, |d, cx| d.handle_escape(cx))
            {
                cx.stop_propagation();
                return;
            }
            if view == View::Home {
                let stage_closed = self.stage.update(cx, |s, cx| s.close_overlay(cx));
                if stage_closed {
                    cx.stop_propagation();
                    return;
                }
            }
            let closed = self.ui.update(cx, |ui, cx| {
                let changed = ui.close_topmost();
                if changed {
                    cx.notify();
                }
                changed
            });
            if closed {
                cx.stop_propagation();
            }
            return;
        }
        let ks = &event.keystroke;
        let cmd = ks.modifiers.platform || ks.modifiers.control;
        if cmd && ks.key == "," {
            self.ui.update(cx, |u, cx| {
                if u.settings_open {
                    u.settings_open = false;
                } else {
                    u.open_settings();
                }
                cx.notify();
            });
            cx.stop_propagation();
            return;
        }
        if cmd && ks.key == "n" {
            self.ui.update(cx, |u, cx| {
                u.open_creating();
                cx.notify();
            });
            cx.stop_propagation();
            return;
        }
        if cmd && ks.key == "l" {
            if let Some(id) = self.instances.read(cx).selected().map(|i| i.id.clone()) {
                AppStore::of(cx).open_console(id, cx);
                cx.stop_propagation();
            }
            return;
        }
        if cmd && ks.key == "z" && !ks.modifiers.shift {
            if let Some(payload) = self.notices.update(cx, |n, cx| n.take_latest_undo(cx)) {
                execute_undo_payload(payload, cx);
                cx.stop_propagation();
            }
            return;
        }
        if self.ui.read(cx).profiles_open {
            if self
                .profile_menu
                .update(cx, |p, cx| p.handle_key_down(event, window, cx))
            {
                cx.stop_propagation();
            }
            return;
        }
        if self.ui.read(cx).has_modal() {
            return;
        }
        if view == View::Home
            && !self.ui.read(cx).drawer
            && !cmd
            && (ks.key == "enter" || ks.key == "space")
            && let Some(sel_id) = self.instances.read(cx).selected().map(|i| i.id.clone())
        {
            let started = self
                .instances
                .update(cx, |insts, cx| insts.play(sel_id.clone(), cx));
            if started && self.settings.read(cx).current.open_console {
                AppStore::of(cx).open_console(sel_id, cx);
            }
            cx.stop_propagation();
            return;
        }
        let handled = match view {
            View::Home => self
                .stage
                .update(cx, |stage, cx| stage.handle_key_down(event, window, cx)),
            View::Discover => self
                .discover
                .as_ref()
                .is_some_and(|d| d.update(cx, |v, cx| v.handle_key_down(event, window, cx))),
        };
        if handled {
            cx.stop_propagation();
        }
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let u = self.ui.read(cx);
        if u.view != View::Home || u.drawer || u.has_modal() {
            return;
        }
        let size = window.viewport_size();
        let x = f32::from(event.position.x);
        let y = f32::from(event.position.y);
        let w = f32::from(size.width);
        let h = f32::from(size.height);

        let glass_moved = self.glass.set_pointer(x, y, w, h);
        let scene_moved = self
            .stage
            .update(cx, |stage, _| stage.on_window_pointer_move(x, y, h));
        if glass_moved || scene_moved {
            window.refresh();
        }
    }

    fn on_external_drag_move(
        &mut self,
        event: &DragMoveEvent<ExternalPaths>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.dragging {
            return;
        }
        self.dragging = true;
        self.drop_opened_at = Instant::now();
        self.drop_counts = DropCounts::default();
        self.drop_ticket = self.drop_ticket.wrapping_add(1);
        let ticket = self.drop_ticket;
        let paths: Vec<PathBuf> = event.drag(cx).paths().to_vec();
        let art = self.current_art(cx);
        let rt = self.bridge.runtime.clone();
        cx.spawn(async move |this, cx| {
            let res = rt
                .spawn_blocking(move || {
                    (
                        tint_for_art(art),
                        cobble_core::instances::library::classify_files(&paths),
                    )
                })
                .await;
            if let Ok((tint, kinds)) = res {
                let _ = this.update(cx, |app, cx| {
                    if app.dragging && app.drop_ticket == ticket {
                        app.drop_tint = tint;
                        app.drop_counts = DropCounts::from_kinds(&kinds);
                        cx.notify();
                    }
                });
            }
        })
        .detach();
        cx.notify();
    }

    fn on_external_drop(
        &mut self,
        paths: &ExternalPaths,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dragging = false;
        self.drop_ticket = self.drop_ticket.wrapping_add(1);
        let owned: Vec<PathBuf> = paths.paths().to_vec();
        cx.notify();
        if owned.is_empty() {
            return;
        }
        let bridge = self.bridge.clone();
        let instances = self.instances.clone();
        let content = self.content.clone();
        let notices = self.notices.clone();
        let lang = self.settings.read(cx).language();
        let rt = bridge.runtime.clone();
        let paths_for_cls = owned.clone();
        cx.spawn(async move |_this, cx| {
            let Ok(kinds) = rt
                .spawn_blocking(move || {
                    cobble_core::instances::library::classify_files(&paths_for_cls)
                })
                .await
            else {
                return;
            };
            cx.update(|cx| {
                let mut content_files = Vec::new();
                let mut mod_count = 0usize;
                let mut unknown_count = 0usize;
                for (path, kind) in owned.iter().zip(kinds.iter().copied()) {
                    match kind {
                        DroppedFile::Instance => {
                            instances.update(cx, |s, cx| s.import_archive(path.clone(), cx));
                        }
                        DroppedFile::Mod => {
                            mod_count += 1;
                            content_files.push(path.clone());
                        }
                        DroppedFile::Resourcepack | DroppedFile::Shader => {
                            content_files.push(path.clone());
                        }
                        DroppedFile::Unknown => {
                            unknown_count += 1;
                        }
                    }
                }
                let target = instances.read(cx).selected().cloned();
                if !content_files.is_empty() {
                    if let Some(target) = target {
                        let target_name = target.name.clone();
                        let vanilla_warn = mod_count > 0 && target.loader.is_none();
                        let notices_cb = notices.clone();
                        content.update(cx, |c, cx| {
                            c.import_files(
                                target,
                                content_files,
                                Some(Box::new(move |added, cx| {
                                    if vanilla_warn && added > 0 {
                                        let msg = tr_fmt(
                                            lang,
                                            "drop.noLoader",
                                            &[("name", &target_name)],
                                        );
                                        notices_cb.update(cx, |n, cx| {
                                            n.show_warning(msg, None, cx);
                                        });
                                    } else if added > 0 && unknown_count > 0 {
                                        let msg = tr_fmt(
                                            lang,
                                            "drop.partial",
                                            &[
                                                ("added", &added.to_string()),
                                                ("name", &target_name),
                                                ("skipped", &unknown_count.to_string()),
                                            ],
                                        );
                                        notices_cb.update(cx, |n, cx| {
                                            n.show_warning(msg, None, cx);
                                        });
                                    } else if added > 0 {
                                        let msg = tr_fmt(
                                            lang,
                                            "drop.added",
                                            &[
                                                ("count", &added.to_string()),
                                                ("name", &target_name),
                                            ],
                                        );
                                        notices_cb.update(cx, |n, cx| {
                                            n.show_success(msg, None, cx);
                                        });
                                    } else {
                                        notices_cb.update(cx, |n, cx| {
                                            n.show_warning(tr(lang, "drop.nothing"), None, cx);
                                        });
                                    }
                                })),
                                cx,
                            );
                        });
                    } else {
                        notices.update(cx, |n, cx| {
                            n.show_warning(tr(lang, "drop.noInstance"), None, cx);
                        });
                    }
                } else if unknown_count > 0 && kinds.iter().all(|k| *k == DroppedFile::Unknown) {
                    notices.update(cx, |n, cx| {
                        n.show_warning(tr(lang, "drop.nothing"), None, cx);
                    });
                }
            });
        })
        .detach();
    }
}

impl Focusable for LauncherApp {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for LauncherApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::render::textures::release_evicted(window, cx);
        if self.dragging && !cx.has_active_drag() {
            self.dragging = false;
        }

        if !self.settings.read(cx).current.setup_done {
            if self.setup.is_none() {
                self.setup = Some(cx.new(SetupView::new));
            }
            return div()
                .relative()
                .size_full()
                .bg(theme::bg())
                .text_color(theme::text())
                .font_family(theme::FONT_BODY)
                .text_size(px(theme::SIZE_BASE))
                .track_focus(&self.focus_handle)
                .children(self.setup.clone())
                .children(render_notice_line(window, cx))
                .into_any_element();
        }
        self.setup = None;
        let view = self.ui.read(cx).view;
        let art = self.current_art(cx);
        let veil = if view == View::Home { 1.14 } else { 0.0 };
        self.glass.begin_frame(art, veil);

        let navbar = render_navbar(
            self.profile_menu.clone(),
            self.nav_track.clone(),
            window,
            cx,
        );

        let main_content = if view == View::Home {
            self.last_view = View::Home;
            self.stage.clone().into_any_element()
        } else {
            // Ensure 3D scene stays hidden while on Discover view.
            self.glass.with_scene(|s| s.set_visible(false, false));
            let entered = self.last_view != View::Discover;
            self.last_view = View::Discover;
            let disc = self
                .discover
                .get_or_insert_with(|| cx.new(DiscoverView::new))
                .clone();
            if entered {
                disc.update(cx, |d, _| d.request_autofocus());
            }
            disc.into_any_element()
        };

        let (creating, settings_open, has_incompat, has_crash, duplicating) = {
            let u = self.ui.read(cx);
            (
                u.creating,
                u.settings_open,
                u.incompatible.is_some(),
                u.crash.is_some(),
                u.duplicating.clone(),
            )
        };

        self.new_instance = creating.then(|| {
            self.new_instance
                .take()
                .unwrap_or_else(|| cx.new(NewInstanceView::new))
        });

        self.settings_panel = settings_open.then(|| {
            self.settings_panel
                .take()
                .unwrap_or_else(|| cx.new(SettingsPanelView::new))
        });

        self.incompatible_dialog = has_incompat.then(|| {
            self.incompatible_dialog
                .take()
                .unwrap_or_else(|| cx.new(IncompatibleDialogView::new))
        });

        self.crash_dialog = has_crash.then(|| {
            self.crash_dialog
                .take()
                .unwrap_or_else(|| cx.new(CrashDialogView::new))
        });

        if let Some(inst) = duplicating {
            let needs_new = self
                .duplicate_dialog
                .as_ref()
                .is_none_or(|(id, _)| id != &inst.id);
            if needs_new {
                let id = inst.id.clone();
                self.duplicate_dialog = Some((id, cx.new(|cx| DuplicateDialogView::new(inst, cx))));
            }
        } else {
            self.duplicate_dialog = None;
        }

        let notice_line = render_notice_line(window, cx);

        let drop_overlay = if self.dragging {
            let lang = self.settings.read(cx).language();
            let target_name = self.instances.read(cx).selected().map(|i| i.name.clone());
            let app_ent = cx.entity().clone();
            Some(render_drop_overlay(
                self.drop_tint,
                self.drop_counts,
                target_name.as_deref(),
                self.drop_opened_at,
                lang,
                move |cx| {
                    app_ent.update(cx, |app, cx| {
                        app.dragging = false;
                        app.drop_ticket = app.drop_ticket.wrapping_add(1);
                        cx.notify();
                    });
                },
                window,
            ))
        } else {
            None
        };

        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(theme::bg())
            .text_color(theme::text())
            .font_family(theme::FONT_BODY)
            .text_size(px(theme::SIZE_BASE))
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_drag_move::<ExternalPaths>(cx.listener(Self::on_external_drag_move))
            .on_drop::<ExternalPaths>(cx.listener(Self::on_external_drop))
            .child(glass_backdrop(self.glass.clone()))
            .child(
                div()
                    .relative()
                    .size_full()
                    .flex()
                    .flex_col()
                    .child(navbar)
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .overflow_hidden()
                            .child(main_content),
                    ),
            )
            .children(self.new_instance.clone())
            .children(self.settings_panel.clone())
            .children(self.incompatible_dialog.clone())
            .children(self.crash_dialog.clone())
            .children(self.duplicate_dialog.as_ref().map(|(_, d)| d.clone()))
            .children(notice_line)
            .children(drop_overlay)
            .children(resize_edges(window))
            .into_any_element()
    }
}
