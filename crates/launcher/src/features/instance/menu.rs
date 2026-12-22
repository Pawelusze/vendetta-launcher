use cobble_core::instances::Instance;
use gpui::{AnyElement, App, Pixels, Point, Window};

use crate::i18n::tr;
use crate::state::store::AppStore;
use crate::ui::context_menu::{context_menu, menu_divider, menu_item};

pub struct InstanceMenuState {
    pub instance: Instance,
    pub position: Point<Pixels>,
    pub armed: bool,
}

pub fn render_instance_menu(
    menu: &InstanceMenuState,
    show_manage: bool,
    window: &Window,
    on_rename: impl Fn(&mut Window, &mut App) + 'static,
    on_arm: impl Fn(&mut Window, &mut App) + 'static,
    on_close: impl Fn(&mut Window, &mut App) + Clone + 'static,
    cx: &App,
) -> AnyElement {
    let store = AppStore::of(cx);
    let lang = store.lang(cx);
    let busy = store.instances.read(cx).is_busy(&menu.instance.id);
    let inst_id = menu.instance.id.clone();
    let inst_for_dup = menu.instance.clone();
    let mut items = Vec::new();

    if show_manage {
        let id = inst_id.clone();
        let close = on_close.clone();
        items.push(menu_item(
            "im-manage",
            tr(lang, "menu.manage"),
            false,
            false,
            false,
            move |_, window, cx| {
                let s = AppStore::of(cx);
                s.instances
                    .update(cx, |insts, cx| insts.select(id.clone(), cx));
                s.ui.update(cx, |u, cx| {
                    u.drawer = true;
                    cx.notify();
                });
                close(window, cx);
            },
        ));
    }

    {
        let id = inst_id.clone();
        let close = on_close.clone();
        items.push(menu_item(
            "im-rename",
            tr(lang, "menu.rename"),
            false,
            false,
            false,
            move |_, window, cx| {
                AppStore::of(cx)
                    .instances
                    .update(cx, |insts, cx| insts.select(id.clone(), cx));
                on_rename(window, cx);
                close(window, cx);
            },
        ));
    }

    {
        let close = on_close.clone();
        items.push(menu_item(
            "im-duplicate",
            tr(lang, "instance.duplicate"),
            false,
            false,
            false,
            move |_, window, cx| {
                AppStore::of(cx).ui.update(cx, |u, cx| {
                    u.duplicating = Some(inst_for_dup.clone());
                    cx.notify();
                });
                close(window, cx);
            },
        ));
    }

    {
        let id = inst_id.clone();
        let close = on_close.clone();
        items.push(menu_item(
            "im-folder",
            tr(lang, "instance.openFolder"),
            false,
            false,
            false,
            move |_, window, cx| {
                AppStore::of(cx).instances.read(cx).open_directory(&id, cx);
                close(window, cx);
            },
        ));
    }

    items.push(menu_divider());

    {
        let id = inst_id;
        let armed = menu.armed;
        let close = on_close.clone();
        items.push(menu_item(
            "im-delete",
            if armed {
                tr(lang, "instance.confirmDelete")
            } else {
                tr(lang, "instance.delete")
            },
            true,
            armed,
            busy,
            move |_, window, cx| {
                if armed {
                    AppStore::of(cx)
                        .instances
                        .update(cx, |insts, cx| insts.remove(id.clone(), cx));
                    close(window, cx);
                } else {
                    on_arm(window, cx);
                }
            },
        ));
    }

    context_menu(
        "instance-menu",
        menu.position,
        220.0,
        192.0,
        window,
        on_close,
        items,
    )
}
