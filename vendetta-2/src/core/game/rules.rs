use std::env::consts;

use super::meta::{Library, Rule, RuleAction};

const DEMO_FEATURE: &str = "is_demo_user";

#[derive(Clone, Copy, Debug)]
pub struct Platform {
    pub os: &'static str,
    pub arch: &'static str,
}

impl Platform {
    pub fn current() -> Self {
        Self {
            os: match consts::OS {
                "macos" => "osx",
                other => other,
            },
            arch: match consts::ARCH {
                "aarch64" => "arm64",
                "x86_64" => "x86_64",
                other => other,
            },
        }
    }
}

pub fn allowed(rules: &[Rule], platform: Platform) -> bool {
    allowed_for(rules, platform, false)
}

pub fn allowed_for(rules: &[Rule], platform: Platform, demo: bool) -> bool {
    if rules.is_empty() {
        return true;
    }
    rules
        .iter()
        .rfind(|rule| matches_rule(rule, platform, demo))
        .is_some_and(|rule| rule.action == RuleAction::Allow)
}

fn matches_rule(rule: &Rule, platform: Platform, demo: bool) -> bool {
    let os_matches = rule.os.as_ref().is_none_or(|os| {
        os.name.as_deref().is_none_or(|name| name == platform.os)
            && os.arch.as_deref().is_none_or(|arch| arch == platform.arch)
    });
    let features_match = rule.features.as_ref().is_none_or(|features| {
        features
            .iter()
            .all(|(name, required)| *required == (demo && name == DEMO_FEATURE))
    });
    os_matches && features_match
}

pub fn native_classifier(library: &Library, platform: Platform) -> Option<String> {
    let template = library.natives.as_ref()?.get(platform.os)?;
    Some(template.replace("${arch}", "64"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAC: Platform = Platform {
        os: "osx",
        arch: "arm64",
    };
    const WINDOWS: Platform = Platform {
        os: "windows",
        arch: "x86_64",
    };

    fn rules(json: &str) -> Vec<Rule> {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn empty_rules_allow() {
        assert!(allowed(&[], MAC));
    }

    #[test]
    fn allow_only_listed_os() {
        let list = rules(r#"[{"action":"allow","os":{"name":"osx"}}]"#);
        assert!(allowed(&list, MAC));
        assert!(!allowed(&list, WINDOWS));
    }

    #[test]
    fn last_matching_rule_wins() {
        let list = rules(r#"[{"action":"allow"},{"action":"disallow","os":{"name":"osx"}}]"#);
        assert!(!allowed(&list, MAC));
        assert!(allowed(&list, WINDOWS));
    }

    #[test]
    fn rejects_foreign_arch() {
        let list = rules(r#"[{"action":"allow","os":{"arch":"x86"}}]"#);
        assert!(!allowed(&list, WINDOWS));
    }

    #[test]
    fn feature_gated_rules_stay_off() {
        let list = rules(r#"[{"action":"allow","features":{"is_demo_user":true}}]"#);
        assert!(!allowed(&list, MAC));
    }

    #[test]
    fn demo_feature_turns_on_only_for_demo_sessions() {
        let list = rules(r#"[{"action":"allow","features":{"is_demo_user":true}}]"#);
        assert!(allowed_for(&list, MAC, true));
        assert!(!allowed_for(&list, MAC, false));
    }

    #[test]
    fn expands_native_classifier_arch() {
        let library: Library =
            serde_json::from_str(r#"{"name":"x","natives":{"windows":"natives-windows-${arch}"}}"#)
                .unwrap();
        assert_eq!(
            native_classifier(&library, WINDOWS).as_deref(),
            Some("natives-windows-64")
        );
        assert_eq!(native_classifier(&library, MAC), None);
    }
}
