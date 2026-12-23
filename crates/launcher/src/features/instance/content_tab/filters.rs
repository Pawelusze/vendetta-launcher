use cobble_core::catalog::{SearchHit, SearchSort, Side};
use cobble_core::instances::ContentKind;

use crate::i18n::{Language, tr, tr_opt};
use crate::ui::select::SelectOption;

pub(super) fn contains_ci(haystack: &str, needle_lower: &str) -> bool {
    if needle_lower.is_ascii() && haystack.is_ascii() {
        let nb = needle_lower.as_bytes();
        haystack
            .as_bytes()
            .windows(nb.len())
            .any(|w| w.eq_ignore_ascii_case(nb))
    } else {
        haystack.to_lowercase().contains(needle_lower)
    }
}

pub(super) fn single_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(super) fn kind_tag(kind: ContentKind) -> &'static str {
    match kind {
        ContentKind::Mod => "mod",
        ContentKind::Resourcepack => "resourcepack",
        ContentKind::Shader => "shader",
    }
}

pub(super) fn sort_key(sort: SearchSort) -> &'static str {
    match sort {
        SearchSort::Relevance => "relevance",
        SearchSort::Downloads => "downloads",
        SearchSort::Updated => "updated",
        SearchSort::Newest => "newest",
        SearchSort::Follows => "relevance",
    }
}

pub(super) fn parse_sort(s: &str) -> SearchSort {
    match s {
        "downloads" => SearchSort::Downloads,
        "updated" => SearchSort::Updated,
        "newest" => SearchSort::Newest,
        _ => SearchSort::Relevance,
    }
}

pub(super) fn side_key(side: Option<Side>) -> &'static str {
    match side {
        None => "",
        Some(Side::Client) => "client",
        Some(Side::Server) => "server",
        Some(Side::Both) => "both",
    }
}

pub(super) fn parse_side(s: &str) -> Option<Side> {
    match s {
        "client" => Some(Side::Client),
        "server" => Some(Side::Server),
        "both" => Some(Side::Both),
        _ => None,
    }
}

pub(super) fn side_options(lang: Language) -> Vec<SelectOption> {
    [
        ("", "side.any"),
        ("client", "side.client"),
        ("server", "side.server"),
        ("both", "side.both"),
    ]
    .into_iter()
    .map(|(v, k)| SelectOption::new(v, tr(lang, k)))
    .collect()
}

pub(super) fn side_tag(hit: &SearchHit) -> Option<&'static str> {
    if hit.server_side.as_deref() == Some("unsupported") {
        Some("side.tagClient")
    } else if hit.client_side.as_deref() == Some("unsupported") {
        Some("side.tagServer")
    } else if hit.client_side.as_deref() == Some("required")
        && hit.server_side.as_deref() == Some("required")
    {
        Some("side.tagBoth")
    } else {
        None
    }
}

pub(super) fn category_label(lang: Language, name: &str) -> String {
    let key = format!("category.{name}");
    if let Some(found) = tr_opt(lang, &key) {
        return found.to_owned();
    }
    let words = name.replace('-', " ");
    let mut chars = words.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}
