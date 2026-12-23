use cobble_core::instances::library::ExportFormat;
use cobble_core::instances::{Hooks, Instance};
use gpui::{
    AnyElement, AppContext, Context, Entity, FontWeight, IntoElement, ParentElement, Render,
    Styled, Window, div, prelude::FluentBuilder, px,
};

use crate::features::instance::versions::InstanceVersionsView;
use crate::features::settings::memory_field::{MemoryChange, MemoryField};
use crate::i18n::format::gigabytes;
use crate::i18n::{tr, tr_fmt};
use crate::state::store::AppStore;
use crate::theme;
use crate::ui::button::Button;
use crate::ui::section::{
    row_title, section_group as settings_section, setting_row, stacked_text_row as stacked_row,
};
use crate::ui::segmented::{SegmentedOption, SegmentedStyle, SegmentedTrack, segmented};
use crate::ui::text_input::{TextInput, TextInputEvent};

#[derive(Clone, Copy, PartialEq, Eq)]
enum MemMode {
    Auto,
    Custom,
}

pub struct InstanceSettingsView {
    instance_id: String,
    name_input: Entity<TextInput>,
    versions: Entity<InstanceVersionsView>,
    mem_custom: bool,
    mem_value: u32,
    mem_track: SegmentedTrack,
    memory_field: Entity<MemoryField>,
    hook_pre: Entity<TextInput>,
    hook_post: Entity<TextInput>,
    hook_wrap: Entity<TextInput>,
    notes_input: Entity<TextInput>,
    armed_delete: bool,
}

impl InstanceSettingsView {
    pub fn new(instance: &Instance, cx: &mut Context<Self>) -> Self {
        let store = AppStore::of(cx);
        let lang = store.lang(cx);
        let mem_custom = instance.memory_override.is_some();
        let mem_value = store.settings.read(cx).memory_for(instance);

        let name_val = instance.name.clone();
        let name_input = cx.new(|cx| {
            let mut inp = TextInput::new("", cx);
            inp.max_len = Some(48);
            inp.set_value(name_val, false, cx);
            inp
        });
        let versions = cx.new(|cx| InstanceVersionsView::new(instance, cx));
        let memory_field = cx.new(|cx| MemoryField::new(mem_value, lang, cx));

        let hook_ph = tr(lang, "hooks.placeholder");
        let pre_val = instance.hooks.pre_launch.clone();
        let post_val = instance.hooks.post_exit.clone();
        let wrap_val = instance.hooks.wrapper.clone();
        let notes_val = instance.notes.clone();

        let hook_pre = cx.new(|cx| {
            let mut inp = TextInput::new(hook_ph, cx);
            inp.set_value(pre_val, false, cx);
            inp
        });
        let hook_post = cx.new(|cx| {
            let mut inp = TextInput::new(hook_ph, cx);
            inp.set_value(post_val, false, cx);
            inp
        });
        let hook_wrap = cx.new(|cx| {
            let mut inp = TextInput::new(hook_ph, cx);
            inp.set_value(wrap_val, false, cx);
            inp
        });
        let notes_input = cx.new(|cx| {
            let mut inp = TextInput::new(tr(lang, "notes.placeholder"), cx);
            inp.multiline = true;
            inp.max_len = Some(20_000);
            inp.set_value(notes_val, false, cx);
            inp
        });

        cx.subscribe(&name_input, |this, _, ev, cx| {
            if matches!(ev, TextInputEvent::Submit | TextInputEvent::Blur) {
                this.commit_name(cx);
            }
        })
        .detach();
        cx.subscribe(&memory_field, |this, _, MemoryChange(mb), cx| {
            this.mem_value = *mb;
            let id = this.instance_id.clone();
            AppStore::of(cx)
                .instances
                .update(cx, |s, cx| s.set_memory(id, Some(*mb), cx));
        })
        .detach();
        for h in [&hook_pre, &hook_post, &hook_wrap] {
            cx.subscribe(h, |this, _, ev, cx| {
                if matches!(ev, TextInputEvent::Submit | TextInputEvent::Blur) {
                    this.commit_hooks(cx);
                }
            })
            .detach();
        }
        cx.subscribe(&notes_input, |this, _, ev, cx| {
            if matches!(ev, TextInputEvent::Blur) {
                this.commit_notes(cx);
            }
        })
        .detach();

        cx.observe(&store.instances, |_, _, cx| cx.notify())
            .detach();
        cx.observe(&store.settings, |this, _, cx| {
            let lang = AppStore::of(cx).lang(cx);
            let ph = tr(lang, "hooks.placeholder");
            this.hook_pre.update(cx, |i, _| i.set_placeholder(ph));
            this.hook_post.update(cx, |i, _| i.set_placeholder(ph));
            this.hook_wrap.update(cx, |i, _| i.set_placeholder(ph));
            this.notes_input
                .update(cx, |i, _| i.set_placeholder(tr(lang, "notes.placeholder")));
            cx.notify();
        })
        .detach();

        Self {
            instance_id: instance.id.clone(),
            name_input,
            versions,
            mem_custom,
            mem_value,
            mem_track: SegmentedTrack::new(),
            memory_field,
            hook_pre,
            hook_post,
            hook_wrap,
            notes_input,
            armed_delete: false,
        }
    }

    pub fn close_overlays(&mut self, cx: &mut Context<Self>) -> bool {
        self.versions.update(cx, |v, cx| v.close_overlays(cx))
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

    fn commit_name(&mut self, cx: &mut Context<Self>) {
        let Some(inst) = self.current_instance(cx) else {
            return;
        };
        let draft = self.name_input.read(cx).value.trim().to_owned();
        if !draft.is_empty() && draft != inst.name {
            AppStore::of(cx)
                .instances
                .update(cx, |s, cx| s.rename(inst.id, draft, cx));
        } else if draft.is_empty() {
            let fallback = inst.name;
            self.name_input
                .update(cx, |i, cx| i.set_value(fallback, false, cx));
        }
    }

    fn commit_hooks(&mut self, cx: &mut Context<Self>) {
        let Some(inst) = self.current_instance(cx) else {
            return;
        };
        let next = Hooks {
            pre_launch: self.hook_pre.read(cx).value.trim().to_owned(),
            post_exit: self.hook_post.read(cx).value.trim().to_owned(),
            wrapper: self.hook_wrap.read(cx).value.trim().to_owned(),
        };
        if next != inst.hooks {
            AppStore::of(cx)
                .instances
                .update(cx, |s, cx| s.save_hooks(inst.id, next, cx));
        }
    }

    fn commit_notes(&mut self, cx: &mut Context<Self>) {
        let Some(inst) = self.current_instance(cx) else {
            return;
        };
        let next = self.notes_input.read(cx).value.clone();
        if next != inst.notes {
            AppStore::of(cx)
                .instances
                .update(cx, |s, cx| s.save_notes(inst.id, next, cx));
        }
    }

    fn set_mem_mode(&mut self, mode: MemMode, cx: &mut Context<Self>) {
        let custom = mode == MemMode::Custom;
        if self.mem_custom == custom {
            return;
        }
        self.mem_custom = custom;
        let id = self.instance_id.clone();
        let value = custom.then_some(self.mem_value);
        AppStore::of(cx)
            .instances
            .update(cx, |s, cx| s.set_memory(id, value, cx));
        cx.notify();
    }
}

impl Render for InstanceSettingsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(instance) = self.current_instance(cx) else {
            return div().into_any_element();
        };
        let store = AppStore::of(cx);
        let lang = store.lang(cx);
        let busy = store.instances.read(cx).is_busy(&instance.id);
        let auto_mem = store.settings.read(cx).memory_for(&instance);
        self.memory_field
            .update(cx, |m, cx| m.set_value(self.mem_value, lang, cx));

        let this_mem = cx.entity().clone();
        let mem_seg = segmented(
            "inst-mem-mode",
            self.mem_track.clone(),
            if self.mem_custom {
                MemMode::Custom
            } else {
                MemMode::Auto
            },
            vec![
                SegmentedOption {
                    value: MemMode::Auto,
                    label: tr(lang, "memory.auto").into(),
                },
                SegmentedOption {
                    value: MemMode::Custom,
                    label: tr(lang, "memory.custom").into(),
                },
            ],
            SegmentedStyle {
                small: true,
                plain: false,
                compact_tabs: false,
            },
            move |mode, _, cx| {
                this_mem.update(cx, |v, cx| v.set_mem_mode(mode, cx));
            },
        );

        let mut general_rows: Vec<AnyElement> = vec![
            stacked_row(
                false,
                Some(tr(lang, "instance.name")),
                self.name_input.clone().into_any_element(),
            ),
            stacked_row(true, None, self.versions.clone().into_any_element()),
            setting_row(true)
                .justify_between()
                .gap(px(16.0))
                .child(row_title(tr(lang, "instance.memory")))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .when(!self.mem_custom, |el| {
                            el.child(
                                div()
                                    .text_size(px(theme::SIZE_LG))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::text())
                                    .child(format!("{} GB", gigabytes(lang, auto_mem as f64))),
                            )
                        })
                        .child(mem_seg),
                )
                .into_any_element(),
        ];
        if self.mem_custom {
            general_rows.push(stacked_row(
                true,
                None,
                self.memory_field.clone().into_any_element(),
            ));
        }

        let hooks_rows = vec![
            stacked_row(
                false,
                Some(tr(lang, "hooks.preLaunch")),
                self.hook_pre.clone().into_any_element(),
            ),
            stacked_row(
                true,
                Some(tr(lang, "hooks.postExit")),
                self.hook_post.clone().into_any_element(),
            ),
            stacked_row(
                true,
                Some(tr(lang, "hooks.wrapper")),
                self.hook_wrap.clone().into_any_element(),
            ),
        ];

        let notes_rows = vec![stacked_row(
            false,
            None,
            self.notes_input.clone().into_any_element(),
        )];

        let inst_dup = instance.clone();
        let id_zip = instance.id.clone();
        let id_mrpack = instance.id.clone();
        let id_dir = instance.id.clone();

        let backup_rows = vec![
            action_row(
                false,
                tr(lang, "instance.duplicate"),
                None,
                Button::outline("set-dup", tr(lang, "instance.duplicateStart"))
                    .small()
                    .disabled(busy)
                    .on_click(move |_, cx| {
                        AppStore::of(cx).ui.update(cx, |u, cx| {
                            u.duplicating = Some(inst_dup.clone());
                            cx.notify();
                        });
                    }),
            ),
            action_row(
                true,
                tr(lang, "instance.exportTitle"),
                None,
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        Button::outline("set-zip", ".zip")
                            .small()
                            .disabled(busy)
                            .on_click(move |_, cx| {
                                AppStore::of(cx).instances.update(cx, |insts, cx| {
                                    insts.export(id_zip.clone(), ExportFormat::Zip, cx)
                                });
                            }),
                    )
                    .child(
                        Button::outline("set-mrpack", ".mrpack")
                            .small()
                            .disabled(busy)
                            .on_click(move |_, cx| {
                                AppStore::of(cx).instances.update(cx, |insts, cx| {
                                    insts.export(id_mrpack.clone(), ExportFormat::Mrpack, cx);
                                });
                            }),
                    )
                    .into_any_element(),
            ),
            action_row(
                true,
                tr(lang, "instance.folder"),
                None,
                Button::outline("set-folder", tr(lang, "instance.openShort"))
                    .small()
                    .on_click(move |_, cx| {
                        AppStore::of(cx)
                            .instances
                            .read(cx)
                            .open_directory(&id_dir, cx);
                    }),
            ),
        ];

        let armed = self.armed_delete;
        let id_del = instance.id.clone();
        let this_del = cx.entity().clone();
        let delete_confirm_lbl = tr_fmt(
            lang,
            "instance.deleteConfirmNamed",
            &[("name", &instance.name)],
        );
        let delete_label: gpui::SharedString = if armed {
            delete_confirm_lbl.into()
        } else {
            tr(lang, "instance.deleteShort").into()
        };
        let danger_rows = vec![action_row(
            false,
            tr(lang, "instance.delete"),
            Some(tr(lang, "instance.deleteHint")),
            Button::outline("set-del", delete_label)
                .small()
                .danger(armed)
                .disabled(busy)
                .on_click(move |_, cx| {
                    if armed {
                        AppStore::of(cx)
                            .instances
                            .update(cx, |insts, cx| insts.remove(id_del.clone(), cx));
                    }
                    this_del.update(cx, |v, cx| {
                        v.armed_delete = !v.armed_delete;
                        cx.notify();
                    });
                }),
        )];

        div()
            .w_full()
            .pt(px(12.0))
            .pb(px(18.0))
            .flex()
            .flex_col()
            .gap(px(22.0))
            .child(settings_section(tr(lang, "instance.general"), general_rows))
            .child(settings_section(tr(lang, "hooks.title"), hooks_rows))
            .child(settings_section(tr(lang, "notes.title"), notes_rows))
            .child(settings_section(tr(lang, "instance.backup"), backup_rows))
            .child(settings_section(
                tr(lang, "instance.dangerZone"),
                danger_rows,
            ))
            .into_any_element()
    }
}

fn action_row(
    border_top: bool,
    title: &str,
    hint: Option<&str>,
    action: impl IntoElement,
) -> AnyElement {
    setting_row(border_top)
        .justify_between()
        .gap(px(12.0))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme::text())
                        .child(title.to_owned()),
                )
                .when_some(hint, |el, h| {
                    el.child(
                        div()
                            .text_size(px(theme::SIZE_SM))
                            .text_color(theme::muted())
                            .child(h.to_owned()),
                    )
                }),
        )
        .child(action)
        .into_any_element()
}
