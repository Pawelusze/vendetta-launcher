use std::collections::HashSet;
use std::sync::LazyLock;

use cobble_core::instances::Instance;

use crate::render::art::era_of;
use crate::render::textures::hash_str;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockStatus {
    Running,
    Crashed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockSign {
    pub title: String,
    pub caption: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockDef {
    pub id: String,
    pub top: String,
    pub side: String,
    pub front: Option<String>,
    pub tint: Option<String>,
    pub overlay: Option<String>,
    pub icon: Option<String>,
    pub status: Option<BlockStatus>,
    pub base: Option<String>,
    pub sign: Option<BlockSign>,
}

#[derive(Clone, Copy)]
struct RawBlock {
    id: &'static str,
    top: &'static str,
    side: &'static str,
    front: Option<&'static str>,
    tint: Option<&'static str>,
    overlay: Option<&'static str>,
}

impl RawBlock {
    const fn cube(name: &'static str) -> Self {
        Self {
            id: name,
            top: name,
            side: name,
            front: None,
            tint: None,
            overlay: None,
        }
    }

    const fn pillar(side: &'static str, top: &'static str) -> Self {
        Self {
            id: side,
            top,
            side,
            front: None,
            tint: None,
            overlay: None,
        }
    }

    const fn biome(id: &'static str, tint: &'static str) -> Self {
        Self {
            id,
            top: "grass_block_top",
            side: "grass_block_side",
            front: None,
            tint: Some(tint),
            overlay: Some("grass_block_side_overlay"),
        }
    }

    fn to_def(self) -> BlockDef {
        BlockDef {
            id: self.id.to_owned(),
            top: self.top.to_owned(),
            side: self.side.to_owned(),
            front: self.front.map(str::to_owned),
            tint: self.tint.map(str::to_owned),
            overlay: self.overlay.map(str::to_owned),
            icon: None,
            status: None,
            base: None,
            sign: None,
        }
    }
}

const GRASS_RAW: RawBlock = RawBlock::biome("grass:plains", "#91bd59");

const ERAS: &[(&str, Option<RawBlock>)] = &[
    ("26.4", Some(RawBlock::cube("packed_ice_bricks"))),
    (
        "26.3",
        Some(RawBlock::pillar("poplar_log", "poplar_log_top")),
    ),
    ("26.2", Some(RawBlock::cube("sulfur"))),
    ("26.1", None),
    ("1.21.10", None),
    ("1.21.9", Some(RawBlock::cube("copper_block"))),
    (
        "1.21.6",
        Some(RawBlock {
            id: "dried_ghast",
            top: "dried_ghast_hydration_3_top",
            side: "dried_ghast_hydration_3_east",
            front: Some("dried_ghast_hydration_3_north"),
            tint: None,
            overlay: None,
        }),
    ),
    ("1.21.5", None),
    (
        "1.21.4",
        Some(RawBlock::biome("grass:pale_garden", "#778272")),
    ),
    ("1.21.2", None),
    ("1.21", Some(RawBlock::cube("tuff_bricks"))),
    (
        "1.20",
        Some(RawBlock::biome("grass:cherry_grove", "#b6db61")),
    ),
    (
        "1.19",
        Some(RawBlock::biome("grass:mangrove_swamp", "#6a7039")),
    ),
    ("1.18", Some(RawBlock::biome("grass:meadow", "#83bb6d"))),
    ("1.17", Some(RawBlock::cube("amethyst_block"))),
    (
        "1.16",
        Some(RawBlock::pillar("crimson_nylium_side", "crimson_nylium")),
    ),
    (
        "1.15",
        Some(RawBlock {
            id: "bee_nest",
            top: "bee_nest_top",
            side: "bee_nest_side",
            front: Some("bee_nest_front"),
            tint: None,
            overlay: None,
        }),
    ),
    ("1.14", Some(RawBlock::pillar("barrel_side", "barrel_top"))),
    ("1.13", Some(RawBlock::cube("brain_coral_block"))),
    ("1.12", Some(RawBlock::cube("white_glazed_terracotta"))),
    ("1.11", None),
    ("1.10", Some(RawBlock::cube("magma"))),
    ("1.9", Some(RawBlock::cube("end_stone_bricks"))),
    ("1.8", Some(RawBlock::cube("prismarine"))),
    ("1.7", Some(RawBlock::pillar("podzol_side", "podzol_top"))),
    (
        "1.6",
        Some(RawBlock::pillar("hay_block_side", "hay_block_top")),
    ),
    (
        "1.5",
        Some(RawBlock::pillar("quartz_block_side", "quartz_block_top")),
    ),
];

const POOL: &[RawBlock] = &[
    GRASS_RAW,
    RawBlock::cube("dirt"),
    RawBlock::cube("end_stone"),
    RawBlock::cube("stone"),
    RawBlock::cube("cobblestone"),
    RawBlock::cube("oak_planks"),
    RawBlock::cube("netherrack"),
    RawBlock::cube("soul_sand"),
    RawBlock::cube("sand"),
    RawBlock::cube("gravel"),
    RawBlock::cube("obsidian"),
    RawBlock::cube("bricks"),
    RawBlock::cube("mossy_cobblestone"),
    RawBlock::cube("terracotta"),
    RawBlock::cube("clay"),
    RawBlock::cube("glowstone"),
    RawBlock::cube("blackstone"),
    RawBlock::pillar("deepslate", "deepslate_top"),
    RawBlock::pillar("sandstone", "sandstone_top"),
    RawBlock::pillar("oak_log", "oak_log_top"),
    RawBlock::pillar("pumpkin_side", "pumpkin_top"),
    RawBlock::pillar("melon_side", "melon_top"),
    RawBlock::pillar("tnt_side", "tnt_top"),
    RawBlock::pillar("mycelium_side", "mycelium_top"),
    RawBlock::pillar("basalt_side", "basalt_top"),
    RawBlock {
        id: "crafting_table",
        top: "crafting_table_top",
        side: "crafting_table_side",
        front: Some("crafting_table_front"),
        tint: None,
        overlay: None,
    },
];

const EXTRAS: &[RawBlock] = &[
    RawBlock::cube("diamond_block"),
    RawBlock::cube("emerald_block"),
    RawBlock::cube("gold_block"),
    RawBlock::cube("iron_block"),
    RawBlock::cube("lapis_block"),
    RawBlock::cube("redstone_block"),
    RawBlock::cube("coal_block"),
    RawBlock::cube("netherite_block"),
    RawBlock::cube("raw_gold_block"),
    RawBlock::cube("moss_block"),
    RawBlock::cube("mud_bricks"),
    RawBlock::cube("packed_mud"),
    RawBlock::cube("calcite"),
    RawBlock::cube("snow_bricks"),
    RawBlock::cube("chiseled_packed_ice"),
    RawBlock::cube("polished_calcite"),
    RawBlock::cube("polished_calcite_bricks"),
    RawBlock {
        id: "brittle_ice",
        top: "brittle_ice_0",
        side: "brittle_ice_0",
        front: None,
        tint: None,
        overlay: None,
    },
    RawBlock::pillar("calcite_pillar_side", "calcite_pillar_top"),
    RawBlock::cube("sculk"),
    RawBlock::cube("cherry_planks"),
    RawBlock::cube("bamboo_planks"),
    RawBlock::cube("nether_bricks"),
    RawBlock::cube("purpur_block"),
    RawBlock::cube("shroomlight"),
    RawBlock::cube("crying_obsidian"),
    RawBlock::cube("ice"),
    RawBlock::cube("blue_ice"),
    RawBlock::cube("snow"),
    RawBlock::cube("sponge"),
    RawBlock::cube("slime_block"),
    RawBlock::cube("note_block"),
    RawBlock::pillar("bookshelf", "oak_planks"),
    RawBlock::pillar("jukebox_side", "jukebox_top"),
    RawBlock::pillar("target_side", "target_top"),
    RawBlock::pillar("ancient_debris_side", "ancient_debris_top"),
    RawBlock::pillar("warped_nylium_side", "warped_nylium"),
    RawBlock::pillar("ochre_froglight_side", "ochre_froglight_top"),
    RawBlock::pillar("verdant_froglight_side", "verdant_froglight_top"),
    RawBlock::pillar("pearlescent_froglight_side", "pearlescent_froglight_top"),
    RawBlock {
        id: "furnace",
        top: "furnace_top",
        side: "furnace_side",
        front: Some("furnace_front"),
        tint: None,
        overlay: None,
    },
    RawBlock {
        id: "smithing_table",
        top: "smithing_table_top",
        side: "smithing_table_side",
        front: Some("smithing_table_front"),
        tint: None,
        overlay: None,
    },
    RawBlock {
        id: "fletching_table",
        top: "fletching_table_top",
        side: "fletching_table_side",
        front: Some("fletching_table_front"),
        tint: None,
        overlay: None,
    },
];

fn titled(text: &str) -> String {
    text.split('_')
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn block_name(block: &BlockDef) -> String {
    if let Some(rest) = block.id.strip_prefix("grass:") {
        format!("{} Grass", titled(rest))
    } else {
        titled(block.id.strip_suffix("_side").unwrap_or(&block.id))
    }
}

pub static BLOCK_CATALOG: LazyLock<Vec<BlockDef>> = LazyLock::new(|| {
    let mut seen = HashSet::new();
    let mut list = Vec::new();
    for raw in ERAS
        .iter()
        .filter_map(|(_, b)| *b)
        .chain(POOL.iter().copied())
        .chain(EXTRAS.iter().copied())
    {
        if seen.insert(raw.id) {
            list.push(raw.to_def());
        }
    }
    list.sort_by_key(|a| block_name(a).to_lowercase());
    list
});

pub fn grass_block() -> BlockDef {
    GRASS_RAW.to_def()
}

pub fn seeded_block(seed: &str) -> BlockDef {
    let idx = (hash_str(seed) as usize) % POOL.len();
    POOL[idx].to_def()
}

pub fn automatic_block(id: &str, game_version: &str) -> BlockDef {
    if let Some(Some(raw)) = era_of(game_version, ERAS) {
        return raw.to_def();
    }
    let idx = (hash_str(id) as usize) % POOL.len();
    POOL[idx].to_def()
}

pub fn block_for(instance: &Instance, status: Option<BlockStatus>) -> BlockDef {
    let mut block = instance
        .block
        .as_deref()
        .and_then(|chosen| BLOCK_CATALOG.iter().find(|b| b.id == chosen).cloned())
        .unwrap_or_else(|| automatic_block(&instance.id, &instance.game_version));

    let icon = if instance.pack.is_some() {
        instance.icon.clone()
    } else {
        None
    };
    if let Some(ref url) = icon {
        block.id = format!("{}@{url}", block.id);
        block.icon = Some(url.clone());
    }
    let sign = BlockSign {
        title: instance.name.clone(),
        caption: format!("Minecraft {}", instance.game_version),
    };
    block.id = format!("{}~{}|{}", block.id, sign.title, sign.caption);
    block.sign = Some(sign);

    if let Some(st) = status {
        let tag = match st {
            BlockStatus::Running => "running",
            BlockStatus::Crashed => "crashed",
        };
        let base = block.id.clone();
        block.id = format!("{base}#{tag}");
        block.status = Some(st);
        block.base = Some(base);
    }
    block
}
