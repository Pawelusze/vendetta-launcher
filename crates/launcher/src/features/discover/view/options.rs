use cobble_core::game::loader::LoaderKind;
use gpui::Entity;

use super::{ALL_CATEGORIES, ALL_VERSIONS};
use crate::i18n::format::loader_name;
use crate::i18n::{Language, tr};
use crate::state::instances::InstancesState;
use crate::ui::select::SelectOption;

const CATEGORY_TAGS: &[&str] = &[
    "adventure",
    "kitchen-sink",
    "lightweight",
    "optimization",
    "technology",
    "magic",
    "quests",
    "multiplayer",
    "challenging",
    "combat",
];

pub(super) fn category_options(lang: Language) -> Vec<SelectOption> {
    let mut list = Vec::with_capacity(CATEGORY_TAGS.len() + 1);
    list.push(SelectOption::new(
        ALL_CATEGORIES,
        tr(lang, "discover.categories"),
    ));
    for tag in CATEGORY_TAGS {
        let key = format!("category.{tag}");
        list.push(SelectOption::new(*tag, tr(lang, &key)));
    }
    list
}

pub(super) fn version_options(
    lang: Language,
    instances: &Entity<InstancesState>,
    cx: &gpui::App,
) -> Vec<SelectOption> {
    let mut list = vec![SelectOption::new(
        ALL_VERSIONS,
        tr(lang, "discover.version"),
    )];
    if let Some(ref cat) = instances.read(cx).catalog {
        for v in &cat.versions {
            if v.kind == "release" {
                list.push(SelectOption::new(v.id.clone(), v.id.clone()));
            }
        }
    }
    list
}

pub(super) fn loader_options(lang: Language) -> Vec<SelectOption> {
    let mut list = vec![SelectOption::new("", tr(lang, "discover.loader"))];
    list.extend(LoaderKind::ALL.map(|l| SelectOption::new(l.tag(), loader_name(l))));
    list
}
