use cobble_core::auth::Account;
use gpui::{
    AnyElement, App, Entity, IntoElement, ParentElement, Pixels, Point, Styled, Window, div, px,
};

use crate::i18n::tr;
use crate::state::accounts::is_valid_profile_name;
use crate::state::store::AppStore;
use crate::ui::context_menu::{context_menu, menu_item};
use crate::ui::text_input::TextInput;

pub struct AccountMenuState {
    pub account: Account,
    pub position: Point<Pixels>,
    pub renaming: bool,
    pub armed: bool,
}

pub fn render_account_menu(
    menu: &AccountMenuState,
    rename_input: Entity<TextInput>,
    window: &Window,
    on_start_rename: impl Fn(&mut Window, &mut App) + 'static,
    on_arm: impl Fn(&mut Window, &mut App) + 'static,
    on_close: impl Fn(&mut Window, &mut App) + Clone + 'static,
    cx: &App,
) -> AnyElement {
    let lang = AppStore::of(cx).lang(cx);
    let mut items: Vec<AnyElement> = Vec::new();
    if menu.renaming {
        items.push(
            div()
                .w_full()
                .h(px(34.0))
                .flex()
                .items_center()
                .child(rename_input)
                .into_any_element(),
        );
    } else {
        if menu.account.demo {
            items.push(menu_item(
                "am-rename",
                tr(lang, "profile.rename"),
                false,
                false,
                false,
                move |_, window, cx| on_start_rename(window, cx),
            ));
        }
        let id = menu.account.id.clone();
        let armed = menu.armed;
        let close = on_close.clone();
        items.push(menu_item(
            "am-delete",
            if armed {
                tr(lang, "profile.confirmDelete")
            } else {
                tr(lang, "profile.delete")
            },
            true,
            armed,
            false,
            move |_, window, cx| {
                if armed {
                    AppStore::of(cx)
                        .accounts
                        .update(cx, |accs, cx| accs.sign_out(id.clone(), cx));
                    close(window, cx);
                } else {
                    on_arm(window, cx);
                }
            },
        ));
    }

    context_menu(
        "account-menu",
        menu.position,
        220.0,
        120.0,
        window,
        on_close,
        items,
    )
}

pub fn commit_account_rename(account_id: String, draft: &str, cx: &mut App) -> bool {
    if !is_valid_profile_name(draft) {
        return false;
    }
    let name = draft.to_owned();
    AppStore::of(cx)
        .accounts
        .update(cx, |s, cx| s.rename(account_id, name, cx));
    true
}
