use crate::ui::art::{BACKGROUNDS, DEFAULT_BACKGROUND, background_for};
use crate::ui::blocks::{BLOCK_CATALOG, BlockDef, block_for};
use crate::ui::console::ConsoleState;
use crate::ui::discover::DiscoverState;
use crate::ui::drawer::DrawerState;
use crate::ui::i18n::Locale;
use crate::ui::modals::ModalsState;
use crate::ui::render3d;
use crate::ui::widgets::{TextInput, TextInputEvent};
use gpui::{
    App, AppContext, Context, Entity, ExternalPaths, FocusHandle, Focusable, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, ParentElement, Pixels, Point, Render, RenderImage,
    SharedString, StatefulInteractiveElement, Styled, StyledImage, Window, div, img,
    prelude::FluentBuilder, px,
};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use vendetta::core::{
    Account, Accounts, CategoryTag, Compatibility, ContentItem, Core, CoreEvent, GlobalSettings,
    Hooks, Instance, Loader, LoaderKind, MemoryAdvice, Part, Sample, Settings, TaskState,
    VersionCatalog,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MainView {
    Home,
    Discover,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DropdownTarget {
    DiscoverCategory,
    DiscoverVersion,
    SheetVersion,
    NewInstanceVersion,
    DrawerGameVersion,
    DrawerLoaderVersion,
    DrawerLwjgl,
    SettingsLanguage,
}

#[derive(Clone, Debug)]
pub struct OpenDropdown {
    pub target: DropdownTarget,
    pub position: Point<Pixels>,
    pub width: Pixels,
}

#[derive(Clone, Debug)]
pub struct Notice {
    pub message: String,
}

#[derive(Clone, Debug)]
pub struct IncompatiblePrompt {
    pub instance_id: String,
    pub files: Vec<String>,
    pub names: Vec<String>,
}

pub struct LauncherApp {
    pub core: Option<Arc<Core>>,
    pub boot_error: Option<String>,
    pub focus_handle: FocusHandle,
    pub view: MainView,
    pub settings: Settings,
    pub memory_advice: MemoryAdvice,
    pub app_version: String,
    pub instances_path: String,
    pub accounts: Accounts,
    pub instances: Vec<Instance>,
    pub selected_id: Option<String>,
    pub tasks: HashMap<String, TaskState>,
    pub catalog: Option<VersionCatalog>,
    pub categories: Vec<CategoryTag>,
    pub content: Vec<ContentItem>,
    pub content_loading: bool,
    pub content_progress: HashMap<String, (u64, u64)>,
    pub drawer_open: bool,
    pub settings_open: bool,
    pub creating_open: bool,
    pub profiles_open: bool,
    pub console_open: bool,
    pub signing_in: bool,
    pub prism_name: Option<String>,
    pub duplicating: Option<Instance>,
    pub incompatible: Option<IncompatiblePrompt>,
    pub notice: Option<Notice>,
    pub notice_seq: u64,
    pub dragging_paths: Option<Vec<PathBuf>>,
    pub live_sample: Option<Sample>,
    pub profile_demo_input: Entity<TextInput>,
    pub profile_search_input: Entity<TextInput>,
    pub profile_remove_armed: bool,
    pub stage_rename_input: Entity<TextInput>,
    pub renaming_stage: bool,
    pub instance_menu: Option<(Instance, Point<Pixels>)>,
    pub instance_menu_armed: bool,
    pub content_menu: Option<(ContentItem, Point<Pixels>)>,
    pub content_menu_armed: bool,
    pub account_menu: Option<(Account, Point<Pixels>)>,
    pub account_menu_armed: bool,
    pub account_renaming: bool,
    pub account_rename_input: Entity<TextInput>,
    pub open_dropdown: Option<OpenDropdown>,
    pub discover: DiscoverState,
    pub drawer: DrawerState,
    pub console: ConsoleState,
    pub modals: ModalsState,
    pub backdrop_cache: HashMap<(&'static str, bool), Arc<RenderImage>>,
    pub backdrop_pending: HashSet<(&'static str, bool)>,
    pub remote_images: HashMap<String, Arc<RenderImage>>,
    pub remote_pending: HashSet<String>,
    pub raw_textures: Arc<HashMap<String, image::RgbaImage>>,
    pub skin_raw: Option<Arc<image::RgbaImage>>,
    pub skin_head: Option<Arc<RenderImage>>,
    pub skin_bust: Option<Arc<RenderImage>>,
    pub stage_renders: HashMap<(String, bool), Arc<RenderImage>>,
    pub block_tiles: HashMap<&'static str, Arc<RenderImage>>,
    pub ghost_render: Arc<RenderImage>,
}

impl Focusable for LauncherApp {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl LauncherApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let profile_demo_input = cx.new(|cx| {
            TextInput::new("Offline username", cx).with_max_len(16)
        });
        cx.subscribe(&profile_demo_input, |this, _, event, cx| {
            if let TextInputEvent::Submit(name) = event {
                this.add_demo_account(name.clone(), cx);
            }
        })
        .detach();

        let profile_search_input = cx.new(|cx| TextInput::new("Search accounts...", cx).pill());
        cx.subscribe(&profile_search_input, |_, _, event, cx| {
            if let TextInputEvent::Change = event {
                cx.notify();
            }
        })
        .detach();

        let stage_rename_input = cx.new(|cx| TextInput::new("Instance name", cx).with_max_len(48));
        cx.subscribe(&stage_rename_input, |this, _, event, cx| match event {
            TextInputEvent::Submit(val) => {
                this.renaming_stage = false;
                if let Some(id) = this.selected_id.clone()
                    && !val.trim().is_empty()
                {
                    this.rename_instance(id, val.trim().to_string(), cx);
                }
                cx.notify();
            }
            TextInputEvent::Escape => {
                this.renaming_stage = false;
                cx.notify();
            }
            TextInputEvent::Change => {}
        })
        .detach();

        let account_rename_input = cx.new(|cx| TextInput::new("Username", cx).with_max_len(16));
        cx.subscribe(&account_rename_input, |this, _, event, cx| match event {
            TextInputEvent::Submit(val) => {
                if let Some((acc, _)) = this.account_menu.clone() {
                    this.rename_account(acc.id, val.clone(), cx);
                }
                this.account_renaming = false;
                this.account_menu = None;
                cx.notify();
            }
            TextInputEvent::Escape => {
                this.account_renaming = false;
                cx.notify();
            }
            TextInputEvent::Change => {}
        })
        .detach();

        let discover = DiscoverState::new(cx);
        let drawer = DrawerState::new(cx);
        let console = ConsoleState::new(cx);
        let modals = ModalsState::new(cx);

        let mut app = Self {
            core: None,
            boot_error: None,
            focus_handle: cx.focus_handle(),
            view: MainView::Home,
            settings: Settings::default(),
            memory_advice: MemoryAdvice {
                standard: 4096,
                modpack: 6144,
            },
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            instances_path: String::new(),
            accounts: Accounts::default(),
            instances: Vec::new(),
            selected_id: None,
            tasks: HashMap::new(),
            catalog: None,
            categories: Vec::new(),
            content: Vec::new(),
            content_loading: false,
            content_progress: HashMap::new(),
            drawer_open: false,
            settings_open: false,
            creating_open: false,
            profiles_open: false,
            console_open: false,
            signing_in: false,
            prism_name: None,
            duplicating: None,
            incompatible: None,
            notice: None,
            notice_seq: 0,
            dragging_paths: None,
            live_sample: None,
            profile_demo_input,
            profile_search_input,
            profile_remove_armed: false,
            stage_rename_input,
            renaming_stage: false,
            instance_menu: None,
            instance_menu_armed: false,
            content_menu: None,
            content_menu_armed: false,
            account_menu: None,
            account_menu_armed: false,
            account_renaming: false,
            account_rename_input,
            open_dropdown: None,
            discover,
            drawer,
            console,
            modals,
            backdrop_cache: HashMap::new(),
            backdrop_pending: HashSet::new(),
            remote_images: HashMap::new(),
            remote_pending: HashSet::new(),
            raw_textures: Arc::new(HashMap::new()),
            skin_raw: None,
            skin_head: None,
            skin_bust: None,
            stage_renders: HashMap::new(),
            block_tiles: HashMap::new(),
            ghost_render: render3d::render_ghost_cube(),
        };

        window.focus(&app.focus_handle);
        app.ensure_backdrop(DEFAULT_BACKGROUND, true, cx);
        app.bootstrap(cx);
        app
    }

    pub fn locale(&self) -> Locale {
        Locale::from_code(&self.settings.language)
    }

    pub fn selected(&self) -> Option<&Instance> {
        let id = self.selected_id.as_deref()?;
        self.instances.iter().find(|i| i.id == id)
    }

    pub fn active_account(&self) -> Option<&Account> {
        let active = self.accounts.active.as_deref()?;
        self.accounts.entries.iter().find(|a| a.id == active)
    }

    pub fn task_of(&self, id: &str) -> &TaskState {
        self.tasks.get(id).unwrap_or(&TaskState::Idle)
    }

    pub fn is_busy(&self, id: &str) -> bool {
        matches!(
            self.task_of(id),
            TaskState::Preparing
                | TaskState::Downloading { .. }
                | TaskState::Starting
                | TaskState::Running { .. }
        )
    }

    pub fn memory_for(&self, instance: &Instance) -> u32 {
        instance
            .memory_override
            .unwrap_or_else(|| self.settings.memory_for(instance.pack.is_some()))
    }

    pub fn background_asset(&self) -> &'static str {
        if let Some(inst) = self.selected() {
            background_for(&inst.game_version, inst.background.as_deref())
        } else {
            DEFAULT_BACKGROUND
        }
    }

    pub fn ensure_backdrop(&mut self, asset: &'static str, home: bool, cx: &mut Context<Self>) {
        let key = (asset, home);
        if self.backdrop_cache.contains_key(&key) || !self.backdrop_pending.insert(key) {
            return;
        }
        let veil = if home { 1.14 } else { 0.32 };
        cx.spawn(async move |this, cx| {
            let rendered = cx
                .background_executor()
                .spawn(async move { render3d::render_backdrop_image(asset, veil) })
                .await;
            let _ = this.update(cx, |app, cx| {
                app.backdrop_pending.remove(&key);
                if let Some(image) = rendered {
                    app.backdrop_cache.insert(key, image);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn preload_all_backdrops(&mut self, cx: &mut Context<Self>) {
        for entry in BACKGROUNDS {
            self.ensure_backdrop(entry.asset, true, cx);
        }
    }

    pub fn load_game_textures(&mut self, core: Arc<Core>, cx: &mut Context<Self>) {
        let mut names = HashSet::new();
        for block in BLOCK_CATALOG {
            for name in block.texture_names() {
                names.insert(name);
            }
        }
        names.insert("entity/player/wide/steve".to_string());
        names.insert("entity/player/slim/alex".to_string());
        let list: Vec<String> = names.into_iter().collect();

        cx.spawn(async move |this, cx| {
            let bundle = core
                .spawn({
                    let c = Arc::clone(&core);
                    async move { c.game_textures(list).await.ok() }
                })
                .await
                .ok()
                .flatten();
            let Some(bytes) = bundle else {
                return;
            };
            let decoded = cx
                .background_executor()
                .spawn(async move { Arc::new(render3d::unpack_texture_bundle(&bytes)) })
                .await;
            let _ = this.update(cx, |app, cx| {
                app.raw_textures = decoded;
                app.rebuild_block_renders(cx);
                app.load_active_skin(cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn load_active_skin(&mut self, cx: &mut Context<Self>) {
        let account = self.active_account().cloned();
        let slim = account.as_ref().map(|a| a.slim).unwrap_or(false);
        let url = account.as_ref().and_then(|a| a.skin.clone());
        let core = self.core.clone();
        let fallback_textures = Arc::clone(&self.raw_textures);

        cx.spawn(async move |this, cx| {
            let raw = if let (Some(skin_url), Some(core)) = (url, core) {
                core.spawn({
                    let c = Arc::clone(&core);
                    async move { c.skin_texture(&skin_url).await.ok() }
                })
                .await
                .ok()
                .flatten()
                .and_then(|bytes| image::load_from_memory(&bytes).ok())
                .map(|img| img.to_rgba8())
            } else {
                None
            };

            let skin_img = raw.or_else(|| {
                let key = if slim {
                    "entity/player/slim/alex"
                } else {
                    "entity/player/wide/steve"
                };
                fallback_textures
                    .get(key)
                    .or_else(|| fallback_textures.get("entity/player/wide/steve"))
                    .cloned()
            });

            let Some(skin_img) = skin_img else {
                return;
            };
            let (raw_arc, head, bust) = cx
                .background_executor()
                .spawn(async move {
                    let head = render3d::render_skin_head(&skin_img, 64);
                    let bust = render3d::render_skin_bust(&skin_img, slim);
                    (Arc::new(skin_img), head, bust)
                })
                .await;

            let _ = this.update(cx, |app, cx| {
                app.skin_raw = Some(raw_arc);
                app.skin_head = Some(head);
                app.skin_bust = Some(bust);
                app.rebuild_block_renders(cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn rebuild_block_renders(&mut self, cx: &mut Context<Self>) {
        let textures = Arc::clone(&self.raw_textures);
        let skin = self.skin_raw.clone();
        let slim = self.active_account().map(|a| a.slim).unwrap_or(false);
        struct StageSpec {
            id: String,
            block: BlockDef,
            sign: Option<(String, String)>,
        }
        let mut needed = Vec::new();
        for inst in &self.instances {
            let block = block_for(&inst.id, &inst.game_version, inst.block.as_deref());
            let caption = format!("MC {}", inst.game_version);
            needed.push(StageSpec {
                id: inst.id.clone(),
                block,
                sign: Some((inst.name.clone(), caption)),
            });
        }
        if needed.is_empty() {
            needed.push(StageSpec {
                id: "__hero__".to_string(),
                block: crate::ui::blocks::GRASS,
                sign: None,
            });
        }

        cx.spawn(async move |this, cx| {
            let (stage_map, tile_map) = cx
                .background_executor()
                .spawn(async move {
                    let mut stage_map = HashMap::new();
                    for spec in needed {
                        let sign_ref = spec
                            .sign
                            .as_ref()
                            .map(|(t, c)| (t.as_str(), c.as_str()));
                        let plain = render3d::render_stage_slot(
                            spec.block,
                            &textures,
                            sign_ref,
                            None,
                            slim,
                            false,
                        );
                        let with_player = render3d::render_stage_slot(
                            spec.block,
                            &textures,
                            sign_ref,
                            skin.as_deref(),
                            slim,
                            true,
                        );
                        stage_map.insert((spec.id.clone(), false), plain);
                        stage_map.insert((spec.id, true), with_player);
                    }
                    let mut tile_map = HashMap::new();
                    for b in BLOCK_CATALOG {
                        tile_map.insert(b.id, render3d::render_block_tile(*b, &textures, 96));
                    }
                    (stage_map, tile_map)
                })
                .await;

            let _ = this.update(cx, |app, cx| {
                app.stage_renders = stage_map;
                app.block_tiles = tile_map;
                cx.notify();
            });
        })
        .detach();
    }

    pub fn stage_image_for(
        &self,
        key: &str,
        block: BlockDef,
        sign: Option<(&str, &str)>,
        with_player: bool,
    ) -> Arc<RenderImage> {
        if let Some(img) = self.stage_renders.get(&(key.to_string(), with_player)) {
            return Arc::clone(img);
        }
        render3d::render_stage_slot(
            block,
            &self.raw_textures,
            sign,
            self.skin_raw.as_deref(),
            self.active_account().map(|a| a.slim).unwrap_or(false),
            with_player,
        )
    }

    pub fn tile_image_for(&self, block: BlockDef) -> Arc<RenderImage> {
        if let Some(img) = self.block_tiles.get(&block.id) {
            return Arc::clone(img);
        }
        render3d::render_block_tile(block, &self.raw_textures, 96)
    }

    pub fn ensure_remote_image(&mut self, url: String, cx: &mut Context<Self>) {
        if url.is_empty()
            || self.remote_images.contains_key(&url)
            || !self.remote_pending.insert(url.clone())
        {
            return;
        }
        let Some(core) = self.core.clone() else {
            self.remote_pending.remove(&url);
            return;
        };
        let target = url.clone();
        cx.spawn(async move |this, cx| {
            let bytes = core
                .spawn(async move {
                    let client = reqwest::Client::new();
                    let resp = client.get(&target).send().await.ok()?;
                    resp.bytes().await.ok()
                })
                .await
                .ok()
                .flatten();

            let decoded = if let Some(b) = bytes {
                cx.background_executor()
                    .spawn(async move {
                        let img = image::load_from_memory(&b).ok()?;
                        let resized = img.thumbnail(480, 270).to_rgba8();
                        Some(render3d::rgba_to_render_image(resized))
                    })
                    .await
            } else {
                None
            };

            let _ = this.update(cx, |app, cx| {
                app.remote_pending.remove(&url);
                if let Some(image) = decoded {
                    if app.remote_images.len() > 160 {
                        app.remote_images.clear();
                    }
                    app.remote_images.insert(url, image);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn rename_account(&mut self, id: String, name: String, cx: &mut Context<Self>) {
        let Some(core) = &self.core else {
            return;
        };
        match core.rename_account(&id, &name) {
            Ok(accounts) => {
                self.accounts = accounts;
                cx.notify();
            }
            Err(err) => self.set_notice(err.to_string(), cx),
        }
    }

    pub fn start_stage_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(inst) = self.selected().cloned() else {
            return;
        };
        self.drawer_open = false;
        self.instance_menu = None;
        self.renaming_stage = true;
        self.stage_rename_input
            .update(cx, |input, cx| input.set_value(inst.name, cx));
        let focus = self.stage_rename_input.read(cx).focus_handle(cx);
        window.focus(&focus);
        cx.notify();
    }

    pub fn set_notice(&mut self, message: impl Into<String>, cx: &mut Context<Self>) {
        self.notice_seq += 1;
        let seq = self.notice_seq;
        self.notice = Some(Notice {
            message: message.into(),
        });
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(7000))
                .await;
            let _ = this.update(cx, |app, cx| {
                if app.notice_seq == seq {
                    app.notice = None;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn bootstrap(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async { Core::new() }).await;
            match result {
                Ok(core) => {
                    let snapshot = core.snapshot();
                    let settings = core.settings();
                    let advice = core.memory_advice();
                    let version = core.app_version().to_string();
                    let instances_path = core.instances_path().to_string_lossy().to_string();
                    let core_for_events = Arc::clone(&core);
                    let core_for_meta = Arc::clone(&core);
                    let core_for_sample = Arc::clone(&core);

                    let _ = this.update(cx, |app, cx| {
                        app.core = Some(Arc::clone(&core));
                        app.settings = settings.clone();
                        app.memory_advice = advice;
                        app.app_version = version;
                        app.instances_path = instances_path;
                        app.accounts = snapshot.accounts;
                        app.instances = snapshot.instances;
                        app.selected_id = snapshot.selected_instance.or_else(|| {
                            app.instances.first().map(|i| i.id.clone())
                        });
                        app.tasks = snapshot.tasks;
                        app.modals.sync_from_settings(&settings, cx);
                        if let Some(inst) = app.selected().cloned() {
                            let bg = background_for(&inst.game_version, inst.background.as_deref());
                            app.ensure_backdrop(bg, true, cx);
                            app.load_instance_content(inst.id, cx);
                        }
                        app.rebuild_block_renders(cx);
                        app.load_game_textures(Arc::clone(&core), cx);
                        app.load_active_skin(cx);
                        if app.view == MainView::Discover {
                            app.discover.ensure_loaded(app.core.clone(), cx);
                        }
                        if app.drawer_open {
                            app.refresh_drawer_tab(cx);
                        }
                        app.start_event_loop(core_for_events, cx);
                        app.start_sample_loop(core_for_sample, cx);
                        cx.notify();
                    });

                    let catalog = core_for_meta.spawn({
                        let c = Arc::clone(&core_for_meta);
                        async move { c.list_versions().await.ok() }
                    });
                    let categories = core_for_meta.spawn({
                        let c = Arc::clone(&core_for_meta);
                        async move { c.content_categories().await.unwrap_or_default() }
                    });
                    let (catalog, categories) = (
                        catalog.await.ok().flatten(),
                        categories.await.unwrap_or_default(),
                    );
                    let _ = this.update(cx, |app, cx| {
                        if let Some(ref cat) = catalog {
                            app.modals.set_default_version(&cat.latest.release);
                        }
                        app.catalog = catalog;
                        app.categories = categories;
                        cx.notify();
                    });
                }
                Err(err) => {
                    let _ = this.update(cx, |app, cx| {
                        app.boot_error = Some(err.to_string());
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    fn start_event_loop(&self, core: Arc<Core>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let mut rx = core.subscribe();
            loop {
                let step = core
                    .spawn(async move {
                        let evt = rx.recv().await;
                        (rx, evt)
                    })
                    .await;
                let Ok((next_rx, evt)) = step else {
                    break;
                };
                rx = next_rx;
                match evt {
                    Ok(event) => {
                        let keep = this.update(cx, |app, cx| {
                            app.handle_core_event(event, cx);
                        });
                        if keep.is_err() {
                            break;
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
        })
        .detach();
    }

    fn start_sample_loop(&self, core: Arc<Core>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(1200))
                    .await;
                let target = this
                    .read_with(cx, |app, _| {
                        let id = if app.console_open {
                            app.console.target_id.clone()
                        } else {
                            app.selected_id.clone()
                        };
                        let id = id?;
                        if matches!(app.task_of(&id), TaskState::Running { .. }) {
                            Some(id)
                        } else {
                            None
                        }
                    })
                    .ok()
                    .flatten();

                let Some(id) = target else {
                    let _ = this.update(cx, |app, cx| {
                        if app.live_sample.is_some() {
                            app.live_sample = None;
                            cx.notify();
                        }
                    });
                    continue;
                };

                let sample = core
                    .spawn({
                        let c = Arc::clone(&core);
                        async move { c.process_sample(id).await.ok().flatten() }
                    })
                    .await
                    .ok()
                    .flatten();

                let alive = this.update(cx, |app, cx| {
                    app.live_sample = sample.clone();
                    if let Some(ref s) = sample {
                        app.console.record_sample(s);
                    }
                    cx.notify();
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn handle_core_event(&mut self, event: CoreEvent, cx: &mut Context<Self>) {
        match event {
            CoreEvent::TaskState { instance, state } => {
                let finished = matches!(state, TaskState::Idle | TaskState::Failed { .. });
                if let TaskState::Failed { ref failure } = state {
                    self.set_notice(format!("{}: {}", failure.code, failure.detail), cx);
                }
                self.tasks.insert(instance, state);
                if finished && let Some(core) = &self.core {
                    self.instances = core.list_instances();
                }
                cx.notify();
            }
            CoreEvent::ConsoleLines { instance, lines } => {
                if self.console.target_id.as_deref() == Some(instance.as_str()) {
                    self.console.append_lines(lines);
                    cx.notify();
                }
            }
            CoreEvent::ConsoleTarget { instance } => {
                self.open_console_for(instance, cx);
            }
            CoreEvent::OpenConsole { instance } => {
                self.open_console_for(instance, cx);
            }
            CoreEvent::SettingsChanged(settings) => {
                self.settings = settings;
                cx.notify();
            }
            CoreEvent::ContentProgress {
                project_id,
                done,
                total,
            } => {
                if done >= total && total > 0 {
                    self.content_progress.remove(&project_id);
                } else {
                    self.content_progress.insert(project_id, (done, total));
                }
                cx.notify();
            }
            CoreEvent::MinimizeMain | CoreEvent::RestoreMain => {}
        }
    }

    pub fn select_instance(&mut self, id: String, cx: &mut Context<Self>) {
        if self.selected_id.as_deref() == Some(id.as_str()) {
            return;
        }
        self.selected_id = Some(id.clone());
        let bg = self.background_asset();
        self.ensure_backdrop(bg, self.view == MainView::Home, cx);
        if let Some(core) = &self.core {
            let _ = core.select_instance(id.clone());
        }
        self.load_instance_content(id.clone(), cx);
        if self.drawer_open {
            let inst = self.selected().cloned();
            self.drawer.reset_for_instance(&id, inst.as_ref(), cx);
            self.refresh_drawer_tab(cx);
        }
        cx.notify();
    }

    pub fn step_instance(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self.instances.is_empty() {
            return;
        }
        let current = self
            .selected_id
            .as_deref()
            .and_then(|id| self.instances.iter().position(|i| i.id == id))
            .unwrap_or(0) as isize;
        let next = (current + delta).clamp(0, (self.instances.len() - 1) as isize) as usize;
        if let Some(inst) = self.instances.get(next) {
            self.select_instance(inst.id.clone(), cx);
        }
    }

    pub fn toggle_drawer(&mut self, cx: &mut Context<Self>) {
        if self.selected().is_none() {
            return;
        }
        self.drawer_open = !self.drawer_open;
        if self.drawer_open {
            self.settings_open = false;
            self.profiles_open = false;
            if let Some(inst) = self.selected().cloned() {
                self.drawer.reset_for_instance(&inst.id, Some(&inst), cx);
                self.load_instance_content(inst.id, cx);
                self.refresh_drawer_tab(cx);
            }
        }
        cx.notify();
    }

    pub fn load_instance_content(&mut self, instance_id: String, cx: &mut Context<Self>) {
        let Some(core) = self.core.clone() else {
            return;
        };
        self.content_loading = true;
        cx.spawn(async move |this, cx| {
            let loaded = core
                .spawn({
                    let c = Arc::clone(&core);
                    let id = instance_id.clone();
                    async move { c.instance_content(id).await.unwrap_or_default() }
                })
                .await
                .unwrap_or_default();
            let _ = this.update(cx, |app, cx| {
                if app.selected_id.as_deref() == Some(instance_id.as_str()) {
                    app.content = loaded;
                    app.content_loading = false;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn refresh_drawer_tab(&mut self, cx: &mut Context<Self>) {
        let Some(inst) = self.selected().cloned() else {
            return;
        };
        self.drawer.load_active_tab(self.core.clone(), inst, cx);
    }

    pub fn play_selected(&mut self, cx: &mut Context<Self>) {
        let Some(inst) = self.selected().cloned() else {
            return;
        };
        let Some(core) = self.core.clone() else {
            return;
        };
        if self.active_account().is_none() {
            self.profiles_open = true;
            self.set_notice("Add or sign in to an account before playing", cx);
            return;
        }
        let id = inst.id.clone();
        let game_version = inst.game_version.clone();
        let loader_kind = inst.loader.as_ref().map(|l| l.kind);
        cx.spawn(async move |this, cx| {
            let compat = core
                .spawn({
                    let c = Arc::clone(&core);
                    let id = id.clone();
                    async move { c.check_compatibility(&id, &game_version, loader_kind).await.ok() }
                })
                .await
                .ok()
                .flatten();

            if let Some(Compatibility { blocked, .. }) = compat
                && !blocked.is_empty()
            {
                let _ = this.update(cx, |app, cx| {
                    let names: Vec<String> = blocked
                        .iter()
                        .map(|file| {
                            app.content
                                .iter()
                                .find(|c| &c.file == file)
                                .map(|c| c.title.clone())
                                .unwrap_or_else(|| file.clone())
                        })
                        .collect();
                    app.incompatible = Some(IncompatiblePrompt {
                        instance_id: id,
                        files: blocked,
                        names,
                    });
                    cx.notify();
                });
                return;
            }

            let res = core.play(id);
            if let Err(err) = res {
                let _ = this.update(cx, |app, cx| {
                    app.set_notice(err.to_string(), cx);
                });
            }
        })
        .detach();
    }

    pub fn disable_incompatible_and_play(&mut self, cx: &mut Context<Self>) {
        let Some(prompt) = self.incompatible.take() else {
            return;
        };
        let Some(core) = self.core.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let res = core
                .spawn({
                    let c = Arc::clone(&core);
                    async move {
                        for file in &prompt.files {
                            let _ = c
                                .set_content_enabled(prompt.instance_id.clone(), file.clone(), false)
                                .await;
                        }
                        c.play(prompt.instance_id)
                    }
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                if let Some(id) = app.selected_id.clone() {
                    app.load_instance_content(id, cx);
                }
                if let Ok(Err(err)) = res {
                    app.set_notice(err.to_string(), cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn cancel_selected(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.selected_id.clone() else {
            return;
        };
        if let Some(core) = &self.core {
            core.cancel_task(&id);
        }
        cx.notify();
    }

    pub fn create_instance(
        &mut self,
        name: String,
        game_version: String,
        loader: Option<LoaderKind>,
        cx: &mut Context<Self>,
    ) {
        let Some(core) = self.core.clone() else {
            return;
        };
        self.modals.creating = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let res = core
                .spawn({
                    let c = Arc::clone(&core);
                    async move { c.create_instance(name, game_version, loader).await }
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                app.modals.creating = false;
                match res {
                    Ok(Ok(inst)) => {
                        app.instances = core.list_instances();
                        app.selected_id = Some(inst.id.clone());
                        app.creating_open = false;
                        app.modals.new_name.update(cx, |i, cx| i.set_value("", cx));
                        app.rebuild_block_renders(cx);
                        app.load_instance_content(inst.id, cx);
                    }
                    Ok(Err(err)) => app.set_notice(err.to_string(), cx),
                    Err(err) => app.set_notice(err.to_string(), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn rename_instance(&mut self, id: String, name: String, cx: &mut Context<Self>) {
        let Some(core) = &self.core else {
            return;
        };
        match core.rename_instance(&id, &name) {
            Ok(_) => {
                self.instances = core.list_instances();
                self.rebuild_block_renders(cx);
                cx.notify();
            }
            Err(err) => self.set_notice(err.to_string(), cx),
        }
    }

    pub fn set_instance_look(
        &mut self,
        id: String,
        block: Option<String>,
        background: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let Some(core) = &self.core else {
            return;
        };
        match core.set_instance_look(&id, block, background) {
            Ok(_) => {
                self.instances = core.list_instances();
                let bg = self.background_asset();
                self.ensure_backdrop(bg, self.view == MainView::Home, cx);
                self.rebuild_block_renders(cx);
                cx.notify();
            }
            Err(err) => self.set_notice(err.to_string(), cx),
        }
    }

    pub fn set_instance_memory(&mut self, id: String, memory: Option<u32>, cx: &mut Context<Self>) {
        let Some(core) = &self.core else {
            return;
        };
        match core.set_instance_memory(&id, memory) {
            Ok(_) => {
                self.instances = core.list_instances();
                cx.notify();
            }
            Err(err) => self.set_notice(err.to_string(), cx),
        }
    }

    pub fn save_instance_hooks(&mut self, id: String, hooks: Hooks, cx: &mut Context<Self>) {
        let Some(core) = &self.core else {
            return;
        };
        match core.set_instance_hooks(&id, hooks) {
            Ok(_) => {
                self.instances = core.list_instances();
                cx.notify();
            }
            Err(err) => self.set_notice(err.to_string(), cx),
        }
    }

    pub fn save_instance_notes(&mut self, id: String, notes: String, cx: &mut Context<Self>) {
        let Some(core) = &self.core else {
            return;
        };
        match core.set_instance_notes(&id, &notes) {
            Ok(_) => {
                self.instances = core.list_instances();
                cx.notify();
            }
            Err(err) => self.set_notice(err.to_string(), cx),
        }
    }

    pub fn change_instance_versions(
        &mut self,
        id: String,
        game_version: String,
        loader: Option<Loader>,
        lwjgl: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let Some(core) = self.core.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let res = core
                .spawn({
                    let c = Arc::clone(&core);
                    async move { c.change_versions(id, game_version, loader, lwjgl).await }
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                match res {
                    Ok(Ok(_)) => {
                        app.instances = core.list_instances();
                        app.set_notice("Updated instance versions", cx);
                    }
                    Ok(Err(err)) => app.set_notice(err.to_string(), cx),
                    Err(err) => app.set_notice(err.to_string(), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn delete_instance(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(core) = self.core.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let res = core
                .spawn({
                    let c = Arc::clone(&core);
                    let id = id.clone();
                    async move { c.delete_instance(id).await }
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                match res {
                    Ok(Ok(())) => {
                        app.instances = core.list_instances();
                        app.selected_id = app.instances.first().map(|i| i.id.clone());
                        app.drawer_open = false;
                        if let Some(next) = app.selected_id.clone() {
                            app.load_instance_content(next, cx);
                        } else {
                            app.content.clear();
                        }
                    }
                    Ok(Err(err)) => app.set_notice(err.to_string(), cx),
                    Err(err) => app.set_notice(err.to_string(), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn duplicate_instance(
        &mut self,
        id: String,
        name: String,
        parts: Vec<Part>,
        cx: &mut Context<Self>,
    ) {
        let Some(core) = self.core.clone() else {
            return;
        };
        self.duplicating = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let res = core
                .spawn({
                    let c = Arc::clone(&core);
                    async move { c.duplicate_instance(id, name, parts).await }
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                match res {
                    Ok(Ok(inst)) => {
                        app.instances = core.list_instances();
                        app.selected_id = Some(inst.id);
                    }
                    Ok(Err(err)) => app.set_notice(err.to_string(), cx),
                    Err(err) => app.set_notice(err.to_string(), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn export_instance(&mut self, id: String, format: &str, cx: &mut Context<Self>) {
        let Some(core) = self.core.clone() else {
            return;
        };
        let ext = format.to_string();
        cx.spawn(async move |this, cx| {
            let res = core
                .spawn({
                    let c = Arc::clone(&core);
                    async move { c.export_instance(id, &ext).await }
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                match res {
                    Ok(Ok(path)) => app.set_notice(format!("Exported to {}", path.display()), cx),
                    Ok(Err(err)) => app.set_notice(err.to_string(), cx),
                    Err(err) => app.set_notice(err.to_string(), cx),
                }
            });
        })
        .detach();
    }

    pub fn save_settings(&mut self, next: GlobalSettings, cx: &mut Context<Self>) {
        let Some(core) = &self.core else {
            return;
        };
        match core.save_settings(next) {
            Ok(saved) => {
                self.settings = saved;
                cx.notify();
            }
            Err(err) => self.set_notice(err.to_string(), cx),
        }
    }

    pub fn complete_setup(&mut self, cx: &mut Context<Self>) {
        let Some(core) = &self.core else {
            return;
        };
        match core.complete_setup() {
            Ok(saved) => {
                self.settings = saved;
                cx.notify();
            }
            Err(err) => self.set_notice(err.to_string(), cx),
        }
    }

    pub fn sign_in_microsoft(&mut self, cx: &mut Context<Self>) {
        let Some(core) = self.core.clone() else {
            return;
        };
        self.signing_in = true;
        self.profiles_open = false;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let res = core
                .spawn({
                    let c = Arc::clone(&core);
                    async move { c.sign_in().await }
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                app.signing_in = false;
                match res {
                    Ok(Ok(accounts)) => app.accounts = accounts,
                    Ok(Err(err)) => app.set_notice(err.to_string(), cx),
                    Err(err) => app.set_notice(err.to_string(), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn cancel_sign_in(&mut self, cx: &mut Context<Self>) {
        if let Some(core) = &self.core {
            core.cancel_sign_in();
        }
        self.signing_in = false;
        cx.notify();
    }

    pub fn add_demo_account(&mut self, name: String, cx: &mut Context<Self>) {
        let trimmed = name.trim().to_string();
        if trimmed.len() < 3 || trimmed.len() > 16 {
            return;
        }
        let Some(core) = &self.core else {
            return;
        };
        match core.add_demo_profile(&trimmed) {
            Ok(accounts) => {
                self.accounts = accounts;
                self.profile_demo_input.update(cx, |i, cx| i.set_value("", cx));
                cx.notify();
            }
            Err(err) => self.set_notice(err.to_string(), cx),
        }
    }

    pub fn import_prism_account(&mut self, cx: &mut Context<Self>) {
        let Some(core) = self.core.clone() else {
            return;
        };
        self.profiles_open = false;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let res = core
                .spawn({
                    let c = Arc::clone(&core);
                    async move { c.import_prism_account().await }
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                match res {
                    Ok(Ok(accounts)) => app.accounts = accounts,
                    Ok(Err(err)) => app.set_notice(err.to_string(), cx),
                    Err(err) => app.set_notice(err.to_string(), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn select_account(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(core) = &self.core else {
            return;
        };
        match core.select_account(&id) {
            Ok(accounts) => {
                self.accounts = accounts;
                self.profile_remove_armed = false;
                self.load_active_skin(cx);
                cx.notify();
            }
            Err(err) => self.set_notice(err.to_string(), cx),
        }
    }

    pub fn sign_out_account(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(core) = self.core.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let res = core
                .spawn({
                    let c = Arc::clone(&core);
                    async move { c.sign_out(&id).await }
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                match res {
                    Ok(Ok(accounts)) => {
                        app.accounts = accounts;
                        app.profile_remove_armed = false;
                    }
                    Ok(Err(err)) => app.set_notice(err.to_string(), cx),
                    Err(err) => app.set_notice(err.to_string(), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn toggle_profiles(&mut self, cx: &mut Context<Self>) {
        self.profiles_open = !self.profiles_open;
        self.profile_remove_armed = false;
        if self.profiles_open
            && let Some(core) = self.core.clone()
        {
            cx.spawn(async move |this, cx| {
                let name = core
                    .spawn({
                        let c = Arc::clone(&core);
                        async move { c.prism_profile().await }
                    })
                    .await
                    .ok()
                    .flatten();
                let _ = this.update(cx, |app, cx| {
                    app.prism_name = name;
                    cx.notify();
                });
            })
            .detach();
        }
        cx.notify();
    }

    pub fn open_console_for(&mut self, instance_id: String, cx: &mut Context<Self>) {
        self.console_open = true;
        self.console.target_id = Some(instance_id.clone());
        if let Some(core) = &self.core {
            core.set_console_target(instance_id.clone());
            let lines = core.console_lines(&instance_id);
            self.console.set_lines(lines);
        }
        cx.notify();
    }

    pub fn install_pack(&mut self, project_id: String, version_id: String, cx: &mut Context<Self>) {
        let Some(core) = self.core.clone() else {
            return;
        };
        self.discover.installing_project = Some(project_id.clone());
        cx.notify();
        cx.spawn(async move |this, cx| {
            let res = core
                .spawn({
                    let c = Arc::clone(&core);
                    async move { c.install_pack(&project_id, &version_id).await }
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                app.discover.installing_project = None;
                app.discover.sheet = None;
                match res {
                    Ok(Ok(inst)) => {
                        app.instances = core.list_instances();
                        app.selected_id = Some(inst.id);
                        app.view = MainView::Home;
                    }
                    Ok(Err(err)) => app.set_notice(err.to_string(), cx),
                    Err(err) => app.set_notice(err.to_string(), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn install_content(&mut self, project_id: String, cx: &mut Context<Self>) {
        let Some(inst) = self.selected().cloned() else {
            return;
        };
        let Some(core) = self.core.clone() else {
            return;
        };
        self.content_progress.insert(project_id.clone(), (0, 100));
        cx.notify();
        cx.spawn(async move |this, cx| {
            let res = core
                .spawn({
                    let c = Arc::clone(&core);
                    let id = inst.id.clone();
                    let pid = project_id.clone();
                    async move { c.install_content(id, pid, None).await }
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                app.content_progress.remove(&project_id);
                match res {
                    Ok(Ok(_)) => {
                        app.load_instance_content(inst.id, cx);
                    }
                    Ok(Err(err)) => app.set_notice(err.to_string(), cx),
                    Err(err) => app.set_notice(err.to_string(), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn toggle_content(&mut self, file: String, enabled: bool, cx: &mut Context<Self>) {
        let Some(id) = self.selected_id.clone() else {
            return;
        };
        let Some(core) = self.core.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let res = core
                .spawn({
                    let c = Arc::clone(&core);
                    let id = id.clone();
                    async move { c.set_content_enabled(id, file, enabled).await }
                })
                .await;
            let _ = this.update(cx, |app, cx| match res {
                Ok(Ok(())) => app.load_instance_content(id, cx),
                Ok(Err(err)) => app.set_notice(err.to_string(), cx),
                Err(err) => app.set_notice(err.to_string(), cx),
            });
        })
        .detach();
    }

    pub fn remove_content(&mut self, file: String, cx: &mut Context<Self>) {
        let Some(id) = self.selected_id.clone() else {
            return;
        };
        let Some(core) = self.core.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let res = core
                .spawn({
                    let c = Arc::clone(&core);
                    let id = id.clone();
                    async move { c.remove_content(id, file).await }
                })
                .await;
            let _ = this.update(cx, |app, cx| match res {
                Ok(Ok(_)) => app.load_instance_content(id, cx),
                Ok(Err(err)) => app.set_notice(err.to_string(), cx),
                Err(err) => app.set_notice(err.to_string(), cx),
            });
        })
        .detach();
    }

    pub fn handle_dropped_paths(&mut self, paths: &ExternalPaths, cx: &mut Context<Self>) {
        let list: Vec<PathBuf> = paths.paths().to_vec();
        self.dragging_paths = None;
        if list.is_empty() {
            return;
        }
        let Some(core) = self.core.clone() else {
            return;
        };
        let target_id = self.selected_id.clone();
        cx.spawn(async move |this, cx| {
            let kinds = core
                .spawn({
                    let c = Arc::clone(&core);
                    let list = list.clone();
                    async move { c.classify_files(list).await.unwrap_or_default() }
                })
                .await
                .unwrap_or_default();

            let mut content_paths = Vec::new();
            let mut instance_paths = Vec::new();
            for (path, kind) in list.into_iter().zip(kinds) {
                match kind {
                    "instance" => instance_paths.push(path),
                    "mod" | "resourcepack" | "shader" => content_paths.push(path),
                    _ => {}
                }
            }

            let mut imported_count = 0usize;
            for path in instance_paths {
                let res = core
                    .spawn({
                        let c = Arc::clone(&core);
                        async move { c.import_instance(path).await }
                    })
                    .await;
                if let Ok(Ok(_)) = res {
                    imported_count += 1;
                }
            }

            if !content_paths.is_empty()
                && let Some(ref id) = target_id
            {
                let res = core
                    .spawn({
                        let c = Arc::clone(&core);
                        let id = id.clone();
                        async move { c.import_content(id, content_paths).await }
                    })
                    .await;
                if let Ok(Ok(added)) = res {
                    imported_count += added;
                }
            }

            let _ = this.update(cx, |app, cx| {
                app.instances = core.list_instances();
                if let Some(id) = app.selected_id.clone() {
                    app.load_instance_content(id, cx);
                }
                if imported_count > 0 {
                    app.set_notice(format!("Imported {imported_count} item(s)"), cx);
                } else {
                    app.set_notice("No recognized mod, pack, or instance files", cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        if key == "escape" {
            if self.open_dropdown.is_some() {
                self.open_dropdown = None;
            } else if self.instance_menu.is_some() {
                self.instance_menu = None;
                self.instance_menu_armed = false;
            } else if self.content_menu.is_some() {
                self.content_menu = None;
                self.content_menu_armed = false;
            } else if self.account_menu.is_some() {
                self.account_menu = None;
                self.account_menu_armed = false;
                self.account_renaming = false;
            } else if self.renaming_stage {
                self.renaming_stage = false;
            } else if self.incompatible.is_some() {
                self.incompatible = None;
            } else if self.duplicating.is_some() {
                self.duplicating = None;
            } else if self.creating_open {
                self.creating_open = false;
            } else if self.settings_open {
                self.settings_open = false;
            } else if self.console_open {
                self.console_open = false;
            } else if self.discover.sheet.is_some() {
                self.discover.sheet = None;
            } else if self.profiles_open {
                self.profiles_open = false;
            } else if self.drawer_open {
                self.drawer_open = false;
            } else if self.view == MainView::Discover {
                let has_text = !self.discover.search_input.read(cx).value().is_empty();
                if has_text {
                    self.discover
                        .search_input
                        .update(cx, |i, cx| i.set_value("", cx));
                    self.discover.search(self.core.clone(), 0, cx);
                } else {
                    self.view = MainView::Home;
                }
            }
            cx.notify();
            return;
        }
        if self.view == MainView::Home
            && !self.creating_open
            && !self.settings_open
            && !self.console_open
            && !self.profiles_open
            && self.duplicating.is_none()
            && self.settings.setup_done
        {
            if key == "right" {
                self.step_instance(1, cx);
            } else if key == "left" {
                self.step_instance(-1, cx);
            }
        }
    }
}

impl Render for LauncherApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let art = self.background_asset();
        let is_home = self.view == MainView::Home;
        self.ensure_backdrop(art, is_home, cx);
        let backdrop = self
            .backdrop_cache
            .get(&(art, is_home))
            .or_else(|| self.backdrop_cache.get(&(art, true)))
            .cloned();

        div()
            .id("vendetta-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                this.handle_dropped_paths(paths, cx);
            }))
            .relative()
            .size_full()
            .bg(crate::ui::theme::bg())
            .text_color(crate::ui::theme::text())
            .font_family(crate::ui::theme::FONT_BODY)
            .overflow_hidden()
            .when_some(backdrop, |el, image| {
                el.child(
                    div()
                        .absolute()
                        .inset_0()
                        .overflow_hidden()
                        .child(img(image).size_full().object_fit(gpui::ObjectFit::Cover)),
                )
            })
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .size_full()
                    .child(crate::ui::navbar::render_navbar(self, cx))
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_h(px(0.0))
                            .overflow_hidden()
                            .child(match self.view {
                                MainView::Home => crate::ui::stage::render_stage(self, window, cx),
                                MainView::Discover => {
                                    crate::ui::discover::render_discover(self, window, cx)
                                }
                            }),
                    ),
            )
            .when(self.drawer_open && self.view == MainView::Home, |el| {
                el.child(crate::ui::drawer::render_drawer(self, window, cx))
            })
            .when(self.discover.sheet.is_some() && self.view == MainView::Discover, |el| {
                el.child(crate::ui::discover::render_project_sheet(self, cx))
            })
            .when(self.console_open, |el| {
                el.child(crate::ui::console::render_console_modal(self, window, cx))
            })
            .when(self.settings_open, |el| {
                el.child(crate::ui::modals::render_settings_panel(self, cx))
            })
            .when(self.creating_open, |el| {
                el.child(crate::ui::modals::render_new_instance_modal(self, cx))
            })
            .when(self.duplicating.is_some(), |el| {
                el.child(crate::ui::modals::render_duplicate_dialog(self, cx))
            })
            .when(self.incompatible.is_some(), |el| {
                el.child(crate::ui::modals::render_incompatible_dialog(self, cx))
            })
            .when(self.profiles_open, |el| {
                el.child(crate::ui::navbar::render_profile_popover(self, cx))
            })
            .when(self.instance_menu.is_some(), |el| {
                el.child(crate::ui::stage::render_instance_menu(self, cx))
            })
            .when(self.content_menu.is_some(), |el| {
                el.child(crate::ui::drawer::render_content_menu(self, cx))
            })
            .when(self.account_menu.is_some(), |el| {
                el.child(crate::ui::navbar::render_account_menu(self, cx))
            })
            .when(self.open_dropdown.is_some(), |el| {
                el.child(render_dropdown_overlay(self, cx))
            })
            .when(self.notice.is_some(), |el| {
                el.child(crate::ui::modals::render_notice_line(self, cx))
            })
            .when(self.core.is_some() && !self.settings.setup_done, |el| {
                el.child(crate::ui::modals::render_setup_wizard(self, cx))
            })
            .when(self.dragging_paths.is_some(), |el| {
                el.child(crate::ui::modals::render_drop_overlay(self))
            })
    }
}

fn render_dropdown_overlay(app: &LauncherApp, cx: &mut Context<LauncherApp>) -> gpui::AnyElement {
    let Some(dd) = app.open_dropdown.clone() else {
        return div().into_any_element();
    };
    let locale = app.locale();
    let options: Vec<(String, String, bool)> = match dd.target {
        DropdownTarget::DiscoverCategory => {
            let cats = [
                ("", "All categories"),
                ("adventure", "Adventure"),
                ("optimization", "Optimization"),
                ("kitchen-sink", "Kitchen Sink"),
                ("lightweight", "Lightweight"),
                ("technology", "Technology"),
                ("magic", "Magic"),
                ("quests", "Quests"),
                ("multiplayer", "Multiplayer"),
                ("challenging", "Challenging"),
                ("combat", "Combat"),
            ];
            cats.iter()
                .map(|(v, l)| ((*v).to_string(), (*l).to_string(), app.discover.category == *v))
                .collect()
        }
        DropdownTarget::DiscoverVersion => {
            let mut list = vec![(
                String::new(),
                crate::ui::i18n::tr(locale, "discover.anyVersion").to_string(),
                app.discover.version.is_empty(),
            )];
            if let Some(ref cat) = app.catalog {
                for v in cat.versions.iter().filter(|v| v.kind == "release").take(30) {
                    list.push((v.id.clone(), v.id.clone(), app.discover.version == v.id));
                }
            }
            list
        }
        DropdownTarget::SheetVersion => app
            .discover
            .sheet_details
            .as_ref()
            .map(|d| {
                d.versions
                    .iter()
                    .take(30)
                    .map(|v| {
                        let label = if v.version_type == "release" {
                            v.version_number.clone()
                        } else {
                            format!("{} ({})", v.version_number, v.version_type)
                        };
                        (v.id.clone(), label, app.discover.sheet_version_id == v.id)
                    })
                    .collect()
            })
            .unwrap_or_default(),
        DropdownTarget::NewInstanceVersion => app
            .catalog
            .as_ref()
            .map(|cat| {
                cat.versions
                    .iter()
                    .filter(|v| app.modals.new_snapshots || v.kind == "release")
                    .take(40)
                    .map(|v| (v.id.clone(), v.id.clone(), app.modals.new_version == v.id))
                    .collect()
            })
            .unwrap_or_default(),
        DropdownTarget::DrawerGameVersion => app
            .catalog
            .as_ref()
            .map(|cat| {
                cat.versions
                    .iter()
                    .filter(|v| v.kind == "release" || v.id == app.drawer.target_game)
                    .take(35)
                    .map(|v| (v.id.clone(), v.id.clone(), app.drawer.target_game == v.id))
                    .collect()
            })
            .unwrap_or_default(),
        DropdownTarget::DrawerLoaderVersion => app
            .drawer
            .loader_versions
            .iter()
            .take(35)
            .map(|v| (v.clone(), v.clone(), app.drawer.target_loader_ver == *v))
            .collect(),
        DropdownTarget::DrawerLwjgl => {
            let def = app
                .drawer
                .lwjgl_info
                .as_ref()
                .and_then(|i| i.default.as_deref())
                .unwrap_or("auto");
            let mut list = vec![(
                String::new(),
                format!("Default ({def})"),
                app.drawer.target_lwjgl.is_none(),
            )];
            if let Some(ref info) = app.drawer.lwjgl_info {
                for v in &info.options {
                    if info.default.as_deref() != Some(v.as_str()) {
                        list.push((
                            v.clone(),
                            v.clone(),
                            app.drawer.target_lwjgl.as_deref() == Some(v.as_str()),
                        ));
                    }
                }
            }
            list
        }
        DropdownTarget::SettingsLanguage => vec![
            ("en".to_string(), "English".to_string(), app.settings.language == "en"),
            ("pl".to_string(), "Polski".to_string(), app.settings.language == "pl"),
        ],
    };

    let left = dd.position.x.max(px(12.0)).min(px(940.0));
    let top = (dd.position.y + px(8.0)).max(px(60.0)).min(px(460.0));
    let target = dd.target.clone();

    div()
        .id("dropdown-backdrop")
        .absolute()
        .inset_0()
        .occlude()
        .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
            this.open_dropdown = None;
            cx.notify();
        }))
        .child(
            div()
                .id("dropdown-card")
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .absolute()
                .left(left)
                .top(top)
                .w(dd.width.max(px(170.0)))
                .max_h(px(280.0))
                .overflow_y_scroll()
                .p(px(5.0))
                .rounded(crate::ui::theme::radius_m())
                .bg(crate::ui::theme::panel_solid())
                .border_1()
                .border_color(crate::ui::theme::edge_strong())
                .flex()
                .flex_col()
                .gap(px(2.0))
                .children(options.into_iter().enumerate().map(|(ix, (value, label, active))| {
                    let t = target.clone();
                    div()
                        .id(SharedString::from(format!("dd-opt-{ix}")))
                        .flex()
                        .items_center()
                        .justify_between()
                        .h(px(32.0))
                        .px(px(10.0))
                        .rounded(crate::ui::theme::radius_s())
                        .bg(if active {
                            crate::ui::theme::accent_tint()
                        } else {
                            gpui::rgba(0x00000000).into()
                        })
                        .text_size(px(13.0))
                        .text_color(crate::ui::theme::text())
                        .cursor_pointer()
                        .hover(|s| s.bg(crate::ui::theme::raised_hover()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_dropdown = None;
                            match t {
                                DropdownTarget::DiscoverCategory => {
                                    this.discover.category = value.clone();
                                    this.discover.search(this.core.clone(), 0, cx);
                                }
                                DropdownTarget::DiscoverVersion => {
                                    this.discover.version = value.clone();
                                    this.discover.search(this.core.clone(), 0, cx);
                                }
                                DropdownTarget::SheetVersion => {
                                    this.discover.sheet_version_id = value.clone();
                                    this.discover.load_pack_entries(
                                        value.clone(),
                                        this.core.clone(),
                                        cx,
                                    );
                                }
                                DropdownTarget::NewInstanceVersion => {
                                    let bg = background_for(&value, None);
                                    this.ensure_backdrop(bg, true, cx);
                                    this.modals.new_version = value.clone();
                                }
                                DropdownTarget::DrawerGameVersion => {
                                    this.drawer.target_game = value.clone();
                                    if let Some(core) = this.core.clone() {
                                        this.drawer.load_version_options(core, cx);
                                    }
                                }
                                DropdownTarget::DrawerLoaderVersion => {
                                    this.drawer.target_loader_ver = value.clone();
                                }
                                DropdownTarget::DrawerLwjgl => {
                                    this.drawer.target_lwjgl =
                                        (!value.is_empty()).then(|| value.clone());
                                }
                                DropdownTarget::SettingsLanguage => {
                                    this.settings.language = value.clone();
                                    let next =
                                        this.modals.build_global_settings(&this.settings, cx);
                                    this.save_settings(next, cx);
                                }
                            }
                            cx.notify();
                        }))
                        .child(div().truncate().child(label))
                        .when(active, |el| {
                            el.child(crate::ui::widgets::svg_icon(
                                "icons/check.svg",
                                px(13.0),
                                crate::ui::theme::accent(),
                            ))
                        })
                })),
        )
        .into_any_element()
}
