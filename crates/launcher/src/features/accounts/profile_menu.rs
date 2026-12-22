use std::sync::Arc;
use std::time::Instant;

use cobble_core::auth::Account;
use gpui::{
    AnyElement, AppContext, Context, Entity, Focusable, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, ObjectFit, ParentElement, Render,
    StatefulInteractiveElement, Styled, StyledImage, Window, div, img, linear_color_stop,
    linear_gradient, point, prelude::FluentBuilder, px, rgba,
};

use crate::anim;
use crate::features::accounts::account_menu::{
    AccountMenuState, commit_account_rename, render_account_menu,
};
use crate::features::accounts::skin_bust::SkinBustView;
use crate::i18n::format::account_kind;
use crate::i18n::{tr, tr_fmt};
use crate::state::accounts::is_valid_profile_name;
use crate::state::store::AppStore;
use crate::theme;
use crate::ui::button::Button;
use crate::ui::empty_state::{EmptyIcon, empty_state};
use crate::ui::icon::shared_icon;
use crate::ui::label::{LabelColor, eyebrow};
use crate::ui::modal::dismiss_overlay;
use crate::ui::text_input::{TextInput, TextInputEvent};

const SEARCH_FROM: usize = 6;

pub struct ProfileMenuView {
    bust: Option<Entity<SkinBustView>>,
    search_input: Entity<TextInput>,
    demo_input: Entity<TextInput>,
    rename_input: Entity<TextInput>,
    prism_name: Option<String>,
    was_open: bool,
    opened_at: Instant,
    pending_remove: Option<String>,
    hovered_other: Option<String>,
    selected_idx: Option<usize>,
    context_menu: Option<AccountMenuState>,
}

impl ProfileMenuView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let store = AppStore::of(cx);
        let lang = store.lang(cx);

        let search_input = cx.new(|cx| {
            let mut inp = TextInput::new(tr(lang, "profile.search"), cx);
            inp.pill = true;
            inp.font_size = theme::SIZE_MD;
            inp
        });
        let demo_input = cx.new(|cx| {
            let mut inp = TextInput::new(tr(lang, "profile.offlineName"), cx);
            inp.max_len = Some(16);
            inp.font_size = theme::SIZE_MD;
            inp
        });
        let rename_input = cx.new(|cx| {
            let mut inp = TextInput::new("", cx);
            inp.max_len = Some(16);
            inp.font_size = theme::SIZE_MD;
            inp
        });

        cx.subscribe(&search_input, |this, _, ev, cx| match ev {
            TextInputEvent::Change => {
                this.selected_idx = None;
                cx.notify();
            }
            TextInputEvent::Escape if !this.close_overlays(cx) => {
                this.close_panel(cx);
            }
            _ => {}
        })
        .detach();
        cx.subscribe(&demo_input, |this, _, ev, cx| match ev {
            TextInputEvent::Change => cx.notify(),
            TextInputEvent::Submit => this.submit_demo(cx),
            _ => {}
        })
        .detach();
        cx.subscribe(&rename_input, |this, _, ev, cx| match ev {
            TextInputEvent::Submit => this.submit_context_rename(cx),
            TextInputEvent::Escape => {
                this.context_menu = None;
                cx.notify();
            }
            _ => {}
        })
        .detach();

        cx.observe(&store.ui, |this, ui, cx| {
            let open = ui.read(cx).profiles_open;
            if open && !this.was_open {
                this.opened_at = Instant::now();
                this.pending_remove = None;
                this.check_prism(cx);
                AppStore::of(cx)
                    .accounts
                    .update(cx, |a, cx| a.ensure_all_avatars(cx));
            } else if !open && this.was_open {
                this.search_input
                    .update(cx, |i, cx| i.set_value("", false, cx));
                this.pending_remove = None;
                this.selected_idx = None;
            }
            this.was_open = open;
            cx.notify();
        })
        .detach();

        cx.observe(&store.accounts, |this, accounts, cx| {
            if this
                .pending_remove
                .as_ref()
                .is_some_and(|id| !accounts.read(cx).list.entries.iter().any(|a| &a.id == id))
            {
                this.pending_remove = None;
            }
            if let Some(ref bust) = this.bust {
                let active = accounts.read(cx).active().cloned();
                bust.update(cx, |b, cx| b.set_account(active.as_ref(), cx));
            }
            cx.notify();
        })
        .detach();
        cx.observe(&store.settings, |this, _, cx| {
            let lang = AppStore::of(cx).lang(cx);
            this.search_input
                .update(cx, |i, _| i.set_placeholder(tr(lang, "profile.search")));
            this.demo_input.update(cx, |i, _| {
                i.set_placeholder(tr(lang, "profile.offlineName"))
            });
            cx.notify();
        })
        .detach();

        Self {
            bust: None,
            search_input,
            demo_input,
            rename_input,
            prism_name: None,
            was_open: false,
            opened_at: Instant::now(),
            pending_remove: None,
            hovered_other: None,
            selected_idx: None,
            context_menu: None,
        }
    }

    pub fn close_overlays(&mut self, cx: &mut Context<Self>) -> bool {
        if self.context_menu.take().is_some() || self.pending_remove.take().is_some() {
            cx.notify();
            return true;
        }
        false
    }

    pub fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let store = AppStore::of(cx);
        if !store.ui.read(cx).profiles_open
            || self.context_menu.is_some()
            || self.pending_remove.is_some()
        {
            return false;
        }
        if self.demo_input.read(cx).is_focused(window)
            || self.rename_input.read(cx).is_focused(window)
        {
            return false;
        }
        let ks = &event.keystroke;
        if ks.modifiers.platform || ks.modifiers.control || ks.modifiers.alt {
            return false;
        }
        let needle = self.search_input.read(cx).value.trim().to_lowercase();
        let active_id = store.accounts.read(cx).active().map(|a| a.id.clone());
        let others: Vec<String> = store
            .accounts
            .read(cx)
            .list
            .entries
            .iter()
            .filter(|e| active_id.as_deref() != Some(e.id.as_str()))
            .filter(|e| needle.is_empty() || e.name.to_lowercase().contains(&needle))
            .map(|e| e.id.clone())
            .collect();
        if others.is_empty() {
            return false;
        }
        match ks.key.as_str() {
            "down" => {
                let next = match self.selected_idx {
                    None => 0,
                    Some(i) => (i + 1).min(others.len() - 1),
                };
                self.selected_idx = Some(next);
                cx.notify();
                true
            }
            "up" => {
                let next = match self.selected_idx {
                    None => others.len() - 1,
                    Some(i) => i.saturating_sub(1),
                };
                self.selected_idx = Some(next);
                cx.notify();
                true
            }
            "enter" => {
                let idx = self.selected_idx.unwrap_or(0);
                if let Some(id) = others.get(idx).cloned() {
                    store.accounts.update(cx, |a, cx| a.select(id, cx));
                    self.search_input
                        .update(cx, |i, cx| i.set_value("", false, cx));
                    self.selected_idx = None;
                    cx.notify();
                    return true;
                }
                false
            }
            _ => false,
        }
    }

    fn check_prism(&mut self, cx: &mut Context<Self>) {
        let bridge = AppStore::of(cx).bridge;
        cx.spawn(async move |this, cx| {
            let core = bridge.core.clone();
            let name = bridge
                .runtime
                .spawn(async move { core.auth.prism_profile().await })
                .await
                .ok()
                .flatten();
            let _ = this.update(cx, |v, cx| {
                v.prism_name = name;
                cx.notify();
            });
        })
        .detach();
    }

    fn close_panel(&mut self, cx: &mut Context<Self>) {
        AppStore::of(cx).ui.update(cx, |u, cx| {
            u.profiles_open = false;
            cx.notify();
        });
        self.search_input
            .update(cx, |i, cx| i.set_value("", false, cx));
        self.pending_remove = None;
    }

    fn submit_demo(&mut self, cx: &mut Context<Self>) {
        let name = self.demo_input.read(cx).value.clone();
        if !is_valid_profile_name(&name) {
            return;
        }
        AppStore::of(cx)
            .accounts
            .update(cx, |a, cx| a.add_demo(name, cx));
        self.demo_input
            .update(cx, |i, cx| i.set_value("", false, cx));
    }

    fn submit_context_rename(&mut self, cx: &mut Context<Self>) {
        let Some(ref menu) = self.context_menu else {
            return;
        };
        let id = menu.account.id.clone();
        let draft = self.rename_input.read(cx).value.clone();
        if commit_account_rename(id, &draft, cx) {
            self.context_menu = None;
            cx.notify();
        }
    }

    fn open_context(
        &mut self,
        account: Account,
        position: gpui::Point<gpui::Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.close_panel(cx);
        self.context_menu = Some(AccountMenuState {
            account,
            position,
            renaming: false,
            armed: false,
        });
        cx.notify();
    }
}

impl Render for ProfileMenuView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let store = AppStore::of(cx);
        let lang = store.lang(cx);
        let profiles_open = store.ui.read(cx).profiles_open;
        let (signing_in, has_game_account, active, active_avatar) = {
            let acc_state = store.accounts.read(cx);
            let active = acc_state.active().cloned();
            let active_avatar = active.as_ref().and_then(|a| acc_state.avatar_for(a));
            (
                acc_state.signing_in,
                acc_state.list.has_game_account(),
                active,
                active_avatar,
            )
        };

        // Trigger (either .pending signing-in bar or #nav-profile trigger)
        let trigger: AnyElement = if signing_in {
            div()
                .h(px(38.0))
                .flex()
                .items_center()
                .gap(px(12.0))
                .pl(px(14.0))
                .pr(px(8.0))
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(theme::SIZE_BASE))
                .text_color(theme::text())
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(tr(lang, "profile.finish"))
                .child(
                    div()
                        .id("profile-cancel-signin")
                        .h(px(28.0))
                        .px(px(10.0))
                        .flex()
                        .items_center()
                        .rounded(theme::r_s())
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::text())
                        .hover(|s| s.bg(theme::raised()))
                        .on_click(cx.listener(|_this, _, _, cx| {
                            AppStore::of(cx).accounts.read(cx).cancel_sign_in(cx);
                        }))
                        .child(tr(lang, "common.cancel")),
                )
                .into_any_element()
        } else {
            let active_for_ctx = active.clone();
            div()
                .id("nav-profile")
                .h(px(38.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .pl(px(5.0))
                .pr(px(9.0))
                .rounded(theme::r_pill())
                .border_1()
                .border_color(if profiles_open {
                    theme::edge()
                } else {
                    gpui::transparent_black()
                })
                .when(profiles_open, |el| el.bg(theme::raised()))
                .hover(|s| s.bg(theme::raised()).border_color(theme::edge()))
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(theme::SIZE_BASE))
                .text_color(theme::text())
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, ev: &gpui::MouseDownEvent, _, cx| {
                        if let Some(ref acc) = active_for_ctx {
                            cx.stop_propagation();
                            this.open_context(acc.clone(), ev.position, cx);
                        }
                    }),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    let ui = AppStore::of(cx).ui;
                    if ui.read(cx).profiles_open {
                        this.close_panel(cx);
                    } else {
                        ui.update(cx, |u, cx| {
                            u.profiles_open = true;
                            cx.notify();
                        });
                    }
                }))
                .when_some(active.clone(), |el, acc| {
                    el.child(avatar_box(active_avatar.clone(), 24.0))
                        .child(acc.name)
                })
                .when(active.is_none(), |el| {
                    el.child(
                        gpui::div()
                            .text_color(theme::text())
                            .child(shared_icon("plus", 2.0)),
                    )
                    .child(tr(lang, "profile.add"))
                })
                .child(caret_icon(profiles_open))
                .into_any_element()
        };

        // Dropdown panel when profiles_open
        let panel_overlay = if profiles_open && !signing_in {
            let others: Vec<(Account, Option<Arc<gpui::RenderImage>>)> = {
                let acc_state = store.accounts.read(cx);
                acc_state
                    .list
                    .entries
                    .iter()
                    .filter(|e| active.as_ref().is_none_or(|a| a.id != e.id))
                    .map(|e| (e.clone(), acc_state.avatar_for(e)))
                    .collect()
            };
            let vp = window.viewport_size();
            let vh = f32::from(vp.height);
            let panel_opacity = if anim::reduced_motion() {
                1.0
            } else {
                let p = (self.opened_at.elapsed().as_secs_f32() * 1000.0 / 220.0).clamp(0.0, 1.0);
                if p < 1.0 && window.is_window_active() {
                    window.request_animation_frame();
                }
                anim::EASE.eval(p)
            };

            // 1) Active AccountHero
            let hero_el = active.as_ref().map(|acc| {
                let bust = match &self.bust {
                    Some(b) => b.clone(),
                    None => {
                        let created = cx.new(|cx| SkinBustView::new(Some(acc), 176, true, cx));
                        cx.observe(&created, |_, _, cx| cx.notify()).detach();
                        self.bust = Some(created.clone());
                        created
                    }
                };
                let backdrop_img = bust.read(cx).backdrop.clone();

                let hero_account = acc.clone();
                div()
                    .relative()
                    .w_full()
                    .h(px(164.0))
                    .flex_none()
                    .rounded(theme::r_l())
                    .overflow_hidden()
                    .when_some(backdrop_img, |el, backdrop_img| {
                        el.child(
                            img(backdrop_img)
                                .absolute()
                                .inset_0()
                                .size_full()
                                .object_fit(ObjectFit::Fill),
                        )
                    })
                    .child(
                        div()
                            .w_full()
                            .pt(px(6.0))
                            .flex()
                            .justify_center()
                            .child(bust),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(14.0))
                            .right(px(14.0))
                            .bottom(px(12.0))
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .min_w_0()
                            .child(
                                div()
                                    .min_w_0()
                                    .font_family(theme::FONT_DISPLAY)
                                    .text_size(px(theme::SIZE_XL))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::text())
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .whitespace_nowrap()
                                    .child(acc.name.clone()),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .px(px(8.0))
                                    .py(px(3.0))
                                    .rounded(theme::r_pill())
                                    .bg(theme::edge_strong())
                                    .child(eyebrow(
                                        account_kind(lang, acc, has_game_account),
                                        LabelColor::Default,
                                        false,
                                    )),
                            )
                            .child(div().flex_1())
                            .child(
                                div()
                                    .id("active-account-options")
                                    .size(px(30.))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(theme::r_s())
                                    .text_color(theme::soft())
                                    .hover(|s| {
                                        s.bg(theme::raised_hover()).text_color(theme::text())
                                    })
                                    .on_click(cx.listener(
                                        move |this, ev: &gpui::ClickEvent, _, cx| {
                                            this.open_context(
                                                hero_account.clone(),
                                                ev.position(),
                                                cx,
                                            );
                                        },
                                    ))
                                    .child("•••"),
                            ),
                    )
            });

            // 2) Other accounts section
            let needle = self.search_input.read(cx).value.trim().to_lowercase();
            let others_section = if !others.is_empty() {
                let shown: Vec<_> = others
                    .iter()
                    .filter(|(a, _)| needle.is_empty() || a.name.to_lowercase().contains(&needle))
                    .collect();
                let mut rows: Vec<AnyElement> = Vec::with_capacity(shown.len());
                for (idx, (acc, av)) in shown.iter().enumerate() {
                    let is_hov = self.hovered_other.as_deref() == Some(acc.id.as_str());
                    let is_sel = self.selected_idx == Some(idx);
                    let id_h = acc.id.clone();
                    let id_sel = acc.id.clone();
                    let remove_id = acc.id.clone();
                    let acc_ctx = acc.clone();
                    let switch = div()
                        .id(("other-acc", idx))
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .px(px(8.0))
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .rounded(theme::r_m())
                        .when(is_sel, |el| {
                            el.bg(rgba(0xffffff14))
                                .border_1()
                                .border_color(theme::edge_focus())
                        })
                        .when(!is_sel && is_hov, |el| el.bg(theme::raised()))
                        .on_hover(cx.listener(move |this, hovering: &bool, _, cx| {
                            if *hovering {
                                this.hovered_other = Some(id_h.clone());
                            } else if this.hovered_other.as_deref() == Some(id_h.as_str()) {
                                this.hovered_other = None;
                            }
                            cx.notify();
                        }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            AppStore::of(cx)
                                .accounts
                                .update(cx, |a, cx| a.select(id_sel.clone(), cx));
                            this.search_input
                                .update(cx, |i, cx| i.set_value("", false, cx));
                        }))
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, ev: &gpui::MouseDownEvent, _, cx| {
                                cx.stop_propagation();
                                this.open_context(acc_ctx.clone(), ev.position, cx);
                            }),
                        )
                        .child(avatar_box(av.clone(), 28.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::text())
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .child(acc.name.clone()),
                        )
                        .child(if is_hov {
                            div()
                                .flex_none()
                                .text_size(px(theme::SIZE_SM))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme::text())
                                .child(tr(lang, "profile.switch"))
                        } else {
                            div()
                                .flex_none()
                                .text_size(px(theme::SIZE_SM))
                                .text_color(theme::muted())
                                .child(account_kind(lang, acc, has_game_account))
                        });
                    let remove = div()
                        .id(("remove-other", idx))
                        .flex_none()
                        .h(px(30.))
                        .px(px(8.))
                        .flex()
                        .items_center()
                        .rounded(theme::r_s())
                        .text_size(px(theme::SIZE_SM))
                        .text_color(theme::soft())
                        .hover(|s| s.bg(theme::raised_hover()).text_color(theme::danger()))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.pending_remove = Some(remove_id.clone());
                            cx.notify();
                        }))
                        .child(tr(lang, "profile.removeShort"));
                    rows.push(
                        div()
                            .w_full()
                            .h(px(44.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .child(switch)
                            .child(remove)
                            .into_any_element(),
                    );
                }

                Some(
                    div()
                        .w_full()
                        .pt(px(8.0))
                        .px(px(6.0))
                        .pb(px(6.0))
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .px(px(6.0))
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(eyebrow(
                                    tr(lang, "profile.others"),
                                    LabelColor::Default,
                                    false,
                                ))
                                .child(
                                    div()
                                        .min_w(px(20.0))
                                        .px(px(7.0))
                                        .py(px(1.0))
                                        .rounded(theme::r_pill())
                                        .bg(theme::well())
                                        .text_color(theme::muted())
                                        .text_size(px(theme::SIZE_SM))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_center()
                                        .child(others.len().to_string()),
                                ),
                        )
                        .when(others.len() >= SEARCH_FROM, |el| {
                            el.child(self.search_input.clone())
                        })
                        .child(
                            div()
                                .id("profile-others-list")
                                .w_full()
                                .max_h(px(220.0))
                                .overflow_y_scroll()
                                .flex()
                                .flex_col()
                                .when(rows.is_empty(), |el| {
                                    el.child(empty_state(
                                        EmptyIcon::Search,
                                        tr(lang, "profile.noMatch"),
                                        "",
                                        true,
                                        None,
                                    ))
                                })
                                .children(rows),
                        ),
                )
            } else {
                None
            };

            // 3) Add account section
            let demo_valid = is_valid_profile_name(&self.demo_input.read(cx).value);
            let this_demo = cx.entity().clone();
            let add_section = div()
                .w_full()
                .pt(px(8.0))
                .px(px(6.0))
                .pb(px(6.0))
                .when(!others.is_empty(), |el| {
                    el.border_t_1().border_color(theme::edge())
                })
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(div().px(px(6.0)).child(eyebrow(
                    tr(lang, "profile.addTitle"),
                    LabelColor::Default,
                    false,
                )))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .gap(px(6.0))
                        .child(
                            div()
                                .id("profile-add-ms")
                                .flex_1()
                                .min_w_0()
                                .h(px(38.0))
                                .px(px(12.0))
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .rounded(theme::r_m())
                                .bg(theme::raised())
                                .border_1()
                                .border_color(theme::edge())
                                .text_size(px(theme::SIZE_MD))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme::text())
                                .hover(|s| s.bg(theme::raised_hover()))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.close_panel(cx);
                                    AppStore::of(cx).accounts.update(cx, |a, cx| a.sign_in(cx));
                                }))
                                .child(microsoft_logo())
                                .child("Microsoft"),
                        )
                        .when_some(self.prism_name.clone(), |el, pname| {
                            el.child(
                                div()
                                    .id("profile-add-prism")
                                    .flex_1()
                                    .min_w_0()
                                    .h(px(38.0))
                                    .px(px(12.0))
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .rounded(theme::r_m())
                                    .bg(theme::raised())
                                    .border_1()
                                    .border_color(theme::edge())
                                    .text_size(px(theme::SIZE_MD))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme::text())
                                    .hover(|s| s.bg(theme::raised_hover()))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.close_panel(cx);
                                        AppStore::of(cx)
                                            .accounts
                                            .update(cx, |a, cx| a.import_prism(cx));
                                    }))
                                    .child(
                                        div().size(px(14.0)).flex_none().rounded(theme::r_xs()).bg(
                                            linear_gradient(
                                                135.0,
                                                linear_color_stop(rgba(0xf4b14bff), 0.0),
                                                linear_color_stop(rgba(0x3fb7d7ff), 1.0),
                                            ),
                                        ),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .gap(px(4.0))
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .child("Prism")
                                            .child(
                                                div()
                                                    .text_color(theme::muted())
                                                    .overflow_hidden()
                                                    .text_ellipsis()
                                                    .child(pname),
                                            ),
                                    ),
                            )
                        }),
                )
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(div().flex_1().min_w_0().child(self.demo_input.clone()))
                        .child(
                            Button::primary(
                                "profile-add-demo",
                                tr(
                                    lang,
                                    if has_game_account {
                                        "profile.addOffline"
                                    } else {
                                        "profile.addDemo"
                                    },
                                ),
                            )
                            .disabled(!demo_valid)
                            .on_click(move |_, cx| {
                                this_demo.update(cx, |v, cx| v.submit_demo(cx));
                            }),
                        ),
                )
                .when(!has_game_account, |el| {
                    el.child(
                        div()
                            .px(px(6.))
                            .text_size(px(theme::SIZE_SM))
                            .line_height(px(16.))
                            .text_color(theme::muted())
                            .child(tr(lang, "profile.demoHint")),
                    )
                });

            let confirmation = self
                .pending_remove
                .as_ref()
                .and_then(|id| {
                    store
                        .accounts
                        .read(cx)
                        .list
                        .entries
                        .iter()
                        .find(|a| &a.id == id)
                })
                .map(|acc| {
                    let id = acc.id.clone();
                    let cancel = cx.entity();
                    let confirm = cx.entity();
                    div()
                        .p(px(14.))
                        .flex()
                        .flex_col()
                        .gap(px(10.))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::text())
                                .text_size(px(16.))
                                .child(tr_fmt(
                                    lang,
                                    "profile.removeTitle",
                                    &[("name", acc.name.as_str())],
                                )),
                        )
                        .child(
                            div()
                                .text_size(px(13.))
                                .line_height(px(19.))
                                .text_color(theme::soft())
                                .child(tr(lang, "profile.removeHint")),
                        )
                        .child(
                            div()
                                .mt(px(6.))
                                .flex()
                                .justify_end()
                                .gap(px(8.))
                                .child(
                                    Button::outline("acc-cancel", tr(lang, "common.cancel"))
                                        .on_click(move |_, cx| {
                                            cancel.update(cx, |v, cx| {
                                                v.pending_remove = None;
                                                cx.notify();
                                            })
                                        }),
                                )
                                .child(
                                    Button::outline("acc-confirm", tr(lang, "profile.removeShort"))
                                        .danger(true)
                                        .on_click(move |_, cx| {
                                            confirm.update(cx, |v, cx| {
                                                if v.pending_remove.as_ref() != Some(&id) {
                                                    return;
                                                }
                                                v.pending_remove = None;
                                                v.selected_idx = None;
                                                v.search_input
                                                    .update(cx, |i, cx| i.set_value("", false, cx));
                                                AppStore::of(cx)
                                                    .accounts
                                                    .update(cx, |a, cx| a.sign_out(id.clone(), cx));
                                                cx.notify();
                                            })
                                        }),
                                ),
                        )
                });
            let panel = div()
                .id("profile-panel")
                .absolute()
                .top(px(56.0))
                .right(px(22.0))
                .w(px(348.0))
                .max_h(px((vh - 72.0).max(200.0)))
                .overflow_y_scroll()
                .p(px(6.0))
                .flex()
                .flex_col()
                .gap(px(4.0))
                .rounded(theme::r_l())
                .bg(rgba(0x0c0a0bf0))
                .border_1()
                .border_color(theme::edge())
                .shadow(theme::shadow_modal())
                .opacity(panel_opacity)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_scroll(|_, _, cx| cx.stop_propagation())
                .when(confirmation.is_none(), |el| {
                    el.children(hero_el)
                        .children(others_section)
                        .child(add_section)
                })
                .children(confirmation);

            let this_close = cx.entity().clone();
            Some(dismiss_overlay(
                vp,
                70,
                move |_, cx| {
                    this_close.update(cx, |this, cx| this.close_panel(cx));
                },
                panel,
            ))
        } else {
            None
        };

        let ctx_menu_el = self.context_menu.as_ref().map(|menu| {
            let this_ren = cx.entity().clone();
            let this_arm = cx.entity().clone();
            let this_close = cx.entity().clone();
            let cur_name = menu.account.name.clone();
            render_account_menu(
                menu,
                self.rename_input.clone(),
                window,
                move |window, cx| {
                    this_ren.update(cx, |v, cx| {
                        if let Some(ref mut m) = v.context_menu {
                            m.renaming = true;
                        }
                        v.rename_input
                            .update(cx, |i, cx| i.set_value(cur_name.clone(), true, cx));
                        v.rename_input.focus_handle(cx).focus(window, cx);
                        cx.notify();
                    });
                },
                move |_, cx| {
                    this_arm.update(cx, |v, cx| {
                        if let Some(ref mut m) = v.context_menu {
                            m.armed = true;
                            cx.notify();
                        }
                    });
                },
                move |_, cx| {
                    this_close.update(cx, |v, cx| {
                        v.context_menu = None;
                        cx.notify();
                    });
                },
                cx,
            )
        });

        div()
            .flex()
            .items_center()
            .child(trigger)
            .children(panel_overlay)
            .children(ctx_menu_el)
            .into_any_element()
    }
}

fn avatar_box(image: Option<Arc<gpui::RenderImage>>, size: f32) -> AnyElement {
    if let Some(im) = image {
        img(im)
            .size(px(size))
            .flex_none()
            .rounded(theme::r_s())
            .bg(theme::surface())
            .into_any_element()
    } else {
        div()
            .size(px(size))
            .flex_none()
            .rounded(theme::r_s())
            .bg(theme::surface())
            .into_any_element()
    }
}

fn microsoft_logo() -> AnyElement {
    // 4-color Microsoft flag matching ProfileMenu.svelte:126 (15x15px)
    div()
        .size(px(15.0))
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(1.0))
        .child(
            div()
                .flex()
                .gap(px(1.0))
                .child(div().size(px(7.0)).bg(rgba(0xf25022ff)))
                .child(div().size(px(7.0)).bg(rgba(0x7fba00ff))),
        )
        .child(
            div()
                .flex()
                .gap(px(1.0))
                .child(div().size(px(7.0)).bg(rgba(0x00a4efff)))
                .child(div().size(px(7.0)).bg(rgba(0xffb900ff))),
        )
        .into_any_element()
}

fn caret_icon(open: bool) -> AnyElement {
    gpui::canvas(
        |_, _, _| {},
        move |bounds: gpui::Bounds<gpui::Pixels>, _, window, _| {
            let ox = f32::from(bounds.origin.x);
            let oy = f32::from(bounds.origin.y);
            let s = f32::from(bounds.size.width) / 12.0;
            let mut pb = gpui::PathBuilder::stroke(px(1.5 * s));
            if open {
                pb.move_to(point(px(ox + 3.0 * s), px(oy + 7.4 * s)));
                pb.line_to(point(px(ox + 6.0 * s), px(oy + 4.4 * s)));
                pb.line_to(point(px(ox + 9.0 * s), px(oy + 7.4 * s)));
            } else {
                pb.move_to(point(px(ox + 3.0 * s), px(oy + 4.6 * s)));
                pb.line_to(point(px(ox + 6.0 * s), px(oy + 7.6 * s)));
                pb.line_to(point(px(ox + 9.0 * s), px(oy + 4.6 * s)));
            }
            if let Ok(path) = pb.build() {
                window.paint_path(path, theme::muted());
            }
        },
    )
    .size(px(12.0))
    .flex_none()
    .into_any_element()
}
