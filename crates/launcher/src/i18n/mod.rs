mod en;
pub mod format;
mod pl;

const MAX_DETAIL_CHARS: usize = 80;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Pl,
    En,
}

impl Language {
    pub fn from_code(code: &str) -> Self {
        if code.eq_ignore_ascii_case("en") {
            Self::En
        } else {
            Self::Pl
        }
    }
}

pub fn tr_opt(lang: Language, key: &str) -> Option<&'static str> {
    match lang {
        Language::Pl => pl::lookup(key).or_else(|| en::lookup(key)),
        Language::En => en::lookup(key).or_else(|| pl::lookup(key)),
    }
}

pub fn tr(lang: Language, key: &str) -> &'static str {
    tr_opt(lang, key).unwrap_or("")
}

pub fn tr_fmt(lang: Language, key: &str, vars: &[(&str, &str)]) -> String {
    let mut out = tr(lang, key).to_string();
    for (name, value) in vars {
        let needle = format!("{{{name}}}");
        out = out.replace(&needle, value);
    }
    out
}

pub fn error_message(lang: Language, code: &str) -> &'static str {
    let key = match code {
        "network" => "error.network",
        "corruptArchive" => "error.corruptArchive",
        "permissionDenied" => "error.permissionDenied",
        "storage" => "error.storage",
        "keychain" => "error.keychain",
        "checksum" => "error.checksum",
        "authNotConfigured" => "error.authNotConfigured",
        "invalidJavaPath" => "error.invalidJavaPath",
        "authTimedOut" => "error.authTimedOut",
        "authRejected" => "error.authRejected",
        "appNotApproved" => "error.appNotApproved",
        "sessionExpired" => "error.sessionExpired",
        "noXboxProfile" => "error.noXboxProfile",
        "xboxRegionBlocked" => "error.xboxRegionBlocked",
        "xboxChildAccount" => "error.xboxChildAccount",
        "xbox" => "error.xbox",
        "notOwned" => "error.notOwned",
        "notSignedIn" => "error.notSignedIn",
        "unknownVersion" => "error.unknownVersion",
        "noJavaRuntime" => "error.noJavaRuntime",
        "rosettaRequired" => "error.rosettaRequired",
        "gameCrashed" => "error.gameCrashed",
        "busy" => "error.busy",
        "unknownInstance" => "error.unknownInstance",
        "loaderUnavailable" => "error.loaderUnavailable",
        "unsupportedLoader" => "error.unsupportedLoader",
        "processorFailed" => "error.processorFailed",
        "noCompatibleVersion" => "error.noCompatibleVersion",
        "invalidProfileName" => "error.invalidProfileName",
        "unsafePack" => "error.unsafePack",
        "prismSessionExpired" => "error.prismSessionExpired",
        "tooManyAccounts" => "error.tooManyAccounts",
        "hookFailed" => "error.hookFailed",
        _ => "error.generic",
    };
    tr(lang, key)
}

pub fn error_detail_message(lang: Language, code: &str, detail: &str) -> String {
    let base = error_message(lang, code);
    let trimmed = detail.trim();
    if trimmed.is_empty() {
        return base.to_owned();
    }
    match code {
        "invalidJavaPath"
        | "unknownVersion"
        | "noCompatibleVersion"
        | "corruptArchive"
        | "checksum"
        | "permissionDenied"
        | "gameCrashed" => {
            let short = match trimmed.char_indices().nth(MAX_DETAIL_CHARS) {
                Some((end, _)) => format!("{}…", &trimmed[..end]),
                None => trimmed.to_owned(),
            };
            format!("{base} ({short})")
        }
        _ => base.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_polish_error_details_are_cut_between_characters() {
        let detail = format!("a{}", "ł".repeat(100));
        let message = error_detail_message(Language::Pl, "permissionDenied", &detail);
        assert!(message.ends_with(&format!("(a{}…)", "ł".repeat(79))));
    }
}
