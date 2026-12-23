use cobble_core::instances::ContentItem;
use gpui::{
    AnyElement, App, FontWeight, IntoElement, ParentElement, Pixels, Point, Styled, Window, div, px,
};

use crate::i18n::{Language, tr};
use crate::state::store::AppStore;
use crate::theme;
use crate::ui::context_menu::{context_menu, menu_divider, menu_item};

pub struct ContentMenuState {
    pub item: ContentItem,
    pub position: Point<Pixels>,
    pub armed: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn render_content_menu(
    menu: &ContentMenuState,
    instance_id: String,
    locked: bool,
    lang: Language,
    window: &Window,
    on_toggle: impl Fn(&mut Window, &mut App) + 'static,
    on_remove: impl Fn(&mut Window, &mut App) + 'static,
    on_arm: impl Fn(&mut Window, &mut App) + 'static,
    on_close: impl Fn(&mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    let mut items: Vec<AnyElement> = Vec::new();
    items.push(
        div()
            .w_full()
            .px(px(10.0))
            .pt(px(4.0))
            .pb(px(6.0))
            .text_color(theme::muted())
            .text_size(px(theme::SIZE_SM))
            .font_weight(FontWeight::MEDIUM)
            .overflow_hidden()
            .text_ellipsis()
            .whitespace_nowrap()
            .child(menu.item.title.clone())
            .into_any_element(),
    );

    if let Some(ref project) = menu.item.project_id {
        let project = project.clone();
        let close = on_close.clone();
        items.push(menu_item(
            "cm-modrinth",
            tr(lang, "contentMenu.modrinth"),
            false,
            false,
            false,
            move |_, window, cx| {
                if let Ok(url) = cobble_core::links::modrinth_project_url(&project) {
                    cx.open_url(&url);
                }
                close(window, cx);
            },
        ));
    }

    {
        let file = menu.item.file.clone();
        let inst = instance_id;
        let close = on_close.clone();
        items.push(menu_item(
            "cm-reveal",
            tr(lang, "contentMenu.reveal"),
            false,
            false,
            false,
            move |_, window, cx| {
                if let Ok(path) = AppStore::of(cx)
                    .bridge
                    .core
                    .instances
                    .existing_content(&inst, &file)
                {
                    cx.reveal_path(&path);
                }
                close(window, cx);
            },
        ));
    }

    {
        let label = if menu.item.enabled {
            tr(lang, "contentMenu.disable")
        } else {
            tr(lang, "contentMenu.enable")
        };
        let close = on_close.clone();
        items.push(menu_item(
            "cm-toggle",
            label,
            false,
            false,
            locked,
            move |_, window, cx| {
                on_toggle(window, cx);
                close(window, cx);
            },
        ));
    }

    items.push(menu_divider());

    {
        let armed = menu.armed;
        let close = on_close.clone();
        items.push(menu_item(
            "cm-uninstall",
            if armed {
                tr(lang, "contentMenu.confirm")
            } else {
                tr(lang, "contentMenu.uninstall")
            },
            true,
            armed,
            locked,
            move |_, window, cx| {
                if armed {
                    on_remove(window, cx);
                    close(window, cx);
                } else {
                    on_arm(window, cx);
                }
            },
        ));
    }

    let height = if menu.item.project_id.is_some() {
        4.0 * 34.0 + 21.0 + 28.0
    } else {
        3.0 * 34.0 + 21.0 + 28.0
    };

    context_menu(
        "content-menu",
        menu.position,
        230.0,
        height,
        window,
        on_close,
        items,
    )
}
