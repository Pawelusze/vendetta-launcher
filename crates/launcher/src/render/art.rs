#[derive(Clone, Copy, Debug)]
pub struct BackgroundInfo {
    pub key: &'static str,
    pub label: &'static str,
    pub asset_path: &'static str,
}

pub const DEFAULT_BACKGROUND: &str = "deep-freeze";

pub const BACKGROUNDS: &[BackgroundInfo] = &[
    BackgroundInfo {
        key: "deep-freeze",
        label: "Deep Freeze",
        asset_path: "backgrounds/deep-freeze.webp",
    },
    BackgroundInfo {
        key: "wilderness-bound",
        label: "Wilderness Bound",
        asset_path: "backgrounds/wilderness-bound.webp",
    },
    BackgroundInfo {
        key: "chaos-cubed",
        label: "Chaos Cubed",
        asset_path: "backgrounds/chaos-cubed.webp",
    },
    BackgroundInfo {
        key: "tiny-takeover",
        label: "Tiny Takeover",
        asset_path: "backgrounds/tiny-takeover.webp",
    },
    BackgroundInfo {
        key: "mounts-of-mayhem",
        label: "Mounts of Mayhem",
        asset_path: "backgrounds/mounts-of-mayhem.webp",
    },
    BackgroundInfo {
        key: "copper-age",
        label: "The Copper Age",
        asset_path: "backgrounds/copper-age.webp",
    },
    BackgroundInfo {
        key: "chase-the-skies",
        label: "Chase the Skies",
        asset_path: "backgrounds/chase-the-skies.webp",
    },
    BackgroundInfo {
        key: "spring-to-life",
        label: "Spring to Life",
        asset_path: "backgrounds/spring-to-life.webp",
    },
    BackgroundInfo {
        key: "garden-awakens",
        label: "The Garden Awakens",
        asset_path: "backgrounds/garden-awakens.webp",
    },
    BackgroundInfo {
        key: "tricky-trials",
        label: "Tricky Trials",
        asset_path: "backgrounds/tricky-trials.webp",
    },
    BackgroundInfo {
        key: "anniversary",
        label: "15 Years of Minecraft",
        asset_path: "backgrounds/anniversary.webp",
    },
    BackgroundInfo {
        key: "java-edition",
        label: "Java Edition",
        asset_path: "backgrounds/java-edition.webp",
    },
    BackgroundInfo {
        key: "nether-update",
        label: "Nether Update",
        asset_path: "backgrounds/nether-update.webp",
    },
];

const ERAS: &[(&str, &str)] = &[
    ("26.4", "deep-freeze"),
    ("26.3", "wilderness-bound"),
    ("26.2", "chaos-cubed"),
    ("26.1", "tiny-takeover"),
    ("1.21.11", "mounts-of-mayhem"),
    ("1.21.9", "copper-age"),
    ("1.21.6", "chase-the-skies"),
    ("1.21.5", "spring-to-life"),
    ("1.21.4", "garden-awakens"),
    ("1.21", "tricky-trials"),
    ("1.19", "anniversary"),
    ("1.17", "java-edition"),
    ("1.16", "nether-update"),
];

fn version_parts(version: &str) -> Option<([u32; 4], usize)> {
    let base = version.split('-').next()?;
    if base.is_empty() {
        return None;
    }
    let mut parts = [0u32; 4];
    let mut len = 0;
    for part in base.split('.') {
        if len >= parts.len() {
            return None;
        }
        parts[len] = part.parse::<u32>().ok()?;
        len += 1;
    }
    Some((parts, len))
}

pub fn at_least(version: &str, minimum: &str) -> bool {
    let (Some((left, ll)), Some((right, rl))) = (version_parts(version), version_parts(minimum))
    else {
        return false;
    };
    let len = ll.max(rl);
    for i in 0..len {
        let l = left[i];
        let r = right[i];
        if l != r {
            return l > r;
        }
    }
    true
}

pub fn era_of<T: Copy>(version: &str, eras: &[(&str, T)]) -> Option<T> {
    eras.iter()
        .find(|(minimum, _)| at_least(version, minimum))
        .map(|(_, value)| *value)
}

pub fn background_key_for(version: &str, chosen: Option<&str>) -> &'static str {
    if let Some(key) = chosen
        && let Some(entry) = BACKGROUNDS.iter().find(|entry| entry.key == key)
    {
        return entry.key;
    }
    era_of(version, ERAS).unwrap_or("java-edition")
}

pub fn background_asset(key: &str) -> &'static str {
    BACKGROUNDS
        .iter()
        .find(|entry| entry.key == key)
        .map(|entry| entry.asset_path)
        .unwrap_or("backgrounds/deep-freeze.webp")
}
