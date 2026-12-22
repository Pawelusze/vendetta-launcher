pub struct BackgroundEntry {
    pub key: &'static str,
    pub label: &'static str,
    pub asset: &'static str,
}

pub const DEFAULT_BACKGROUND: &str = "backgrounds/wilderness-bound.webp";

pub const BACKGROUNDS: &[BackgroundEntry] = &[
    BackgroundEntry {
        key: "wilderness-bound",
        label: "Wilderness Bound",
        asset: "backgrounds/wilderness-bound.webp",
    },
    BackgroundEntry {
        key: "chaos-cubed",
        label: "Chaos Cubed",
        asset: "backgrounds/chaos-cubed.webp",
    },
    BackgroundEntry {
        key: "tiny-takeover",
        label: "Tiny Takeover",
        asset: "backgrounds/tiny-takeover.webp",
    },
    BackgroundEntry {
        key: "mounts-of-mayhem",
        label: "Mounts of Mayhem",
        asset: "backgrounds/mounts-of-mayhem.webp",
    },
    BackgroundEntry {
        key: "copper-age",
        label: "The Copper Age",
        asset: "backgrounds/copper-age.webp",
    },
    BackgroundEntry {
        key: "chase-the-skies",
        label: "Chase the Skies",
        asset: "backgrounds/chase-the-skies.webp",
    },
    BackgroundEntry {
        key: "spring-to-life",
        label: "Spring to Life",
        asset: "backgrounds/spring-to-life.webp",
    },
    BackgroundEntry {
        key: "garden-awakens",
        label: "The Garden Awakens",
        asset: "backgrounds/garden-awakens.webp",
    },
    BackgroundEntry {
        key: "tricky-trials",
        label: "Tricky Trials",
        asset: "backgrounds/tricky-trials.webp",
    },
    BackgroundEntry {
        key: "anniversary",
        label: "15 Years of Minecraft",
        asset: "backgrounds/anniversary.webp",
    },
    BackgroundEntry {
        key: "java-edition",
        label: "Java Edition",
        asset: "backgrounds/java-edition.webp",
    },
    BackgroundEntry {
        key: "nether-update",
        label: "Nether Update",
        asset: "backgrounds/nether-update.webp",
    },
];

const ERAS: &[(&str, &str)] = &[
    ("26.3", "backgrounds/wilderness-bound.webp"),
    ("26.2", "backgrounds/chaos-cubed.webp"),
    ("26.1", "backgrounds/tiny-takeover.webp"),
    ("1.21.11", "backgrounds/mounts-of-mayhem.webp"),
    ("1.21.9", "backgrounds/copper-age.webp"),
    ("1.21.6", "backgrounds/chase-the-skies.webp"),
    ("1.21.5", "backgrounds/spring-to-life.webp"),
    ("1.21.4", "backgrounds/garden-awakens.webp"),
    ("1.21", "backgrounds/tricky-trials.webp"),
    ("1.19", "backgrounds/anniversary.webp"),
    ("1.17", "backgrounds/java-edition.webp"),
    ("1.16", "backgrounds/nether-update.webp"),
];

pub fn parse_version(version: &str) -> Option<(u32, u32, u32)> {
    let mut parts = version
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty());
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
    let patch = parts.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
    Some((major, minor, patch))
}

pub fn era_of<T: Copy>(version: &str, table: &[(&str, T)]) -> Option<T> {
    let target = parse_version(version)?;
    for (floor, value) in table {
        if let Some(floor_v) = parse_version(floor)
            && target >= floor_v
        {
            return Some(*value);
        }
    }
    None
}

pub fn background_for(version: &str, chosen: Option<&str>) -> &'static str {
    if let Some(key) = chosen
        && let Some(entry) = BACKGROUNDS.iter().find(|entry| entry.key == key)
    {
        return entry.asset;
    }
    era_of(version, ERAS).unwrap_or("backgrounds/java-edition.webp")
}
