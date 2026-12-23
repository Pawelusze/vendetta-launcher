use cobble_core::catalog::ProjectVersion;
use cobble_core::game::loader::LoaderKind;

use crate::i18n::format::loader_name;

pub(super) fn compatibility(v: &ProjectVersion) -> String {
    let loaders = v
        .loaders
        .iter()
        .filter_map(|l| parse_loader(l).map(loader_name))
        .collect::<Vec<_>>()
        .join(", ");
    if loaders.is_empty() {
        v.game_versions.join(", ")
    } else {
        format!("{} · {}", v.game_versions.join(", "), loaders)
    }
}

fn parse_loader(name: &str) -> Option<LoaderKind> {
    match name {
        "fabric" => Some(LoaderKind::Fabric),
        "quilt" => Some(LoaderKind::Quilt),
        "neoforge" => Some(LoaderKind::Neoforge),
        "forge" => Some(LoaderKind::Forge),
        _ => None,
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct PackFilter {
    pub game: Option<String>,
    pub loader: Option<LoaderKind>,
}
impl PackFilter {
    pub(super) fn matches(&self, v: &ProjectVersion) -> bool {
        self.game
            .as_ref()
            .is_none_or(|g| v.game_versions.contains(g))
            && v.loaders
                .iter()
                .filter_map(|l| parse_loader(l))
                .any(|l| self.loader.is_none_or(|wanted| wanted == l))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn version_and_loader_must_match_the_same_release() {
        let release = |game: &str, loader: &str| ProjectVersion {
            id: String::new(),
            project_id: String::new(),
            name: String::new(),
            version_number: String::new(),
            version_type: "release".into(),
            game_versions: vec![game.into()],
            loaders: vec![loader.into()],
            files: vec![],
            dependencies: vec![],
        };
        let versions = [
            release("1.21", "fabric"),
            release("1.20", "forge"),
            release("1.20", "unsupported"),
        ];
        let mut filter = PackFilter::default();
        assert_eq!(versions.iter().filter(|v| filter.matches(v)).count(), 2);
        filter.game = Some("1.20".into());
        assert_eq!(versions.iter().filter(|v| filter.matches(v)).count(), 1);
        filter.loader = Some(LoaderKind::Fabric);
        assert!(!versions.iter().any(|v| filter.matches(v)));
        filter.loader = Some(LoaderKind::Forge);
        assert_eq!(versions.iter().filter(|v| filter.matches(v)).count(), 1);
    }
}
