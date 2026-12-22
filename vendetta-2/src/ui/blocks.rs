use crate::ui::art::era_of;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockDef {
    pub id: &'static str,
    pub label: &'static str,
    pub top_tex: &'static str,
    pub side_tex: &'static str,
    pub front_tex: Option<&'static str>,
    pub overlay_tex: Option<&'static str>,
    pub tint: Option<[u8; 3]>,
    pub fallback_top: [u8; 3],
    pub fallback_side: [u8; 3],
}

impl BlockDef {
    pub fn texture_names(self) -> Vec<String> {
        let mut names = vec![
            format!("block/{}", self.top_tex),
            format!("block/{}", self.side_tex),
        ];
        if let Some(front) = self.front_tex {
            names.push(format!("block/{front}"));
        }
        if let Some(overlay) = self.overlay_tex {
            names.push(format!("block/{overlay}"));
        }
        names
    }
}

const fn cube(
    id: &'static str,
    label: &'static str,
    tex: &'static str,
    top: [u8; 3],
    side: [u8; 3],
) -> BlockDef {
    BlockDef {
        id,
        label,
        top_tex: tex,
        side_tex: tex,
        front_tex: None,
        overlay_tex: None,
        tint: None,
        fallback_top: top,
        fallback_side: side,
    }
}

const fn pillar(
    id: &'static str,
    label: &'static str,
    top_tex: &'static str,
    side_tex: &'static str,
    top: [u8; 3],
    side: [u8; 3],
) -> BlockDef {
    BlockDef {
        id,
        label,
        top_tex,
        side_tex,
        front_tex: None,
        overlay_tex: None,
        tint: None,
        fallback_top: top,
        fallback_side: side,
    }
}

const fn grass(id: &'static str, label: &'static str, tint: [u8; 3]) -> BlockDef {
    BlockDef {
        id,
        label,
        top_tex: "grass_block_top",
        side_tex: "grass_block_side",
        front_tex: None,
        overlay_tex: Some("grass_block_side_overlay"),
        tint: Some(tint),
        fallback_top: tint,
        fallback_side: [124, 89, 61],
    }
}

pub const GRASS: BlockDef = grass("grass:plains", "Plains Grass", [145, 189, 89]);

pub const BLOCK_CATALOG: &[BlockDef] = &[
    GRASS,
    cube("amethyst_block", "Amethyst Block", "amethyst_block", [166, 120, 226], [133, 91, 192]),
    pillar("ancient_debris", "Ancient Debris", "ancient_debris_top", "ancient_debris_side", [111, 83, 73], [92, 66, 57]),
    cube("bamboo_planks", "Bamboo Planks", "bamboo_planks", [212, 190, 99], [185, 162, 75]),
    cube("blackstone", "Blackstone", "blackstone", [59, 54, 64], [44, 40, 49]),
    cube("blue_ice", "Blue Ice", "blue_ice", [116, 167, 253], [92, 142, 232]),
    pillar("bookshelf", "Bookshelf", "oak_planks", "bookshelf", [184, 148, 95], [140, 86, 56]),
    cube("bricks", "Bricks", "bricks", [168, 90, 72], [145, 72, 56]),
    cube("cherry_planks", "Cherry Planks", "cherry_planks", [232, 180, 189], [212, 154, 165]),
    cube("cobblestone", "Cobblestone", "cobblestone", [138, 138, 138], [114, 114, 114]),
    cube("copper_block", "Copper Block", "copper_block", [201, 110, 78], [176, 90, 60]),
    BlockDef {
        id: "crafting_table",
        label: "Crafting Table",
        top_tex: "crafting_table_top",
        side_tex: "crafting_table_side",
        front_tex: Some("crafting_table_front"),
        overlay_tex: None,
        tint: None,
        fallback_top: [184, 134, 82],
        fallback_side: [150, 104, 61],
    },
    pillar("crimson_nylium", "Crimson Nylium", "crimson_nylium", "crimson_nylium_side", [154, 36, 45], [114, 40, 44]),
    cube("crying_obsidian", "Crying Obsidian", "crying_obsidian", [44, 27, 71], [32, 18, 54]),
    pillar("deepslate", "Deepslate", "deepslate_top", "deepslate", [86, 86, 94], [69, 69, 76]),
    cube("diamond_block", "Diamond Block", "diamond_block", [98, 237, 228], [74, 212, 204]),
    cube("emerald_block", "Emerald Block", "emerald_block", [65, 217, 111], [44, 186, 88]),
    cube("end_stone_bricks", "End Stone Bricks", "end_stone_bricks", [227, 228, 168], [201, 202, 142]),
    cube("glowstone", "Glowstone", "glowstone", [242, 200, 116], [217, 167, 78]),
    cube("gold_block", "Gold Block", "gold_block", [251, 225, 75], [230, 194, 41]),
    grass("grass:cherry_grove", "Cherry Grove Grass", [182, 219, 97]),
    grass("grass:pale_garden", "Pale Garden Grass", [119, 130, 114]),
    cube("iron_block", "Iron Block", "iron_block", [227, 227, 227], [199, 199, 199]),
    cube("lapis_block", "Lapis Block", "lapis_block", [43, 88, 184], [32, 69, 150]),
    cube("magma", "Magma", "magma", [214, 91, 26], [158, 53, 18]),
    cube("moss_block", "Moss Block", "moss_block", [109, 140, 50], [89, 117, 39]),
    cube("netherite_block", "Netherite Block", "netherite_block", [76, 71, 74], [59, 55, 58]),
    pillar("oak_log", "Oak Log", "oak_log_top", "oak_log", [179, 142, 89], [110, 83, 50]),
    cube("oak_planks", "Oak Planks", "oak_planks", [184, 148, 95], [158, 125, 77]),
    cube("obsidian", "Obsidian", "obsidian", [33, 24, 51], [23, 16, 36]),
    cube("prismarine", "Prismarine", "prismarine", [99, 166, 156], [78, 140, 131]),
    cube("redstone_block", "Redstone Block", "redstone_block", [232, 23, 47], [194, 18, 38]),
    cube("sculk", "Sculk", "sculk", [16, 40, 51], [11, 29, 38]),
    cube("stone", "Stone", "stone", [141, 141, 141], [118, 118, 118]),
    pillar("tnt", "TNT", "tnt_top", "tnt_side", [217, 67, 54], [194, 53, 41]),
    cube("tuff_bricks", "Tuff Bricks", "tuff_bricks", [109, 112, 104], [90, 93, 86]),
    pillar("warped_nylium", "Warped Nylium", "warped_nylium", "warped_nylium_side", [43, 143, 130], [35, 105, 102]),
];

const ERA_BLOCKS: &[(&str, &str)] = &[
    ("26.3", "oak_log"),
    ("26.2", "gold_block"),
    ("1.21.9", "copper_block"),
    ("1.21.4", "grass:pale_garden"),
    ("1.21", "tuff_bricks"),
    ("1.20", "grass:cherry_grove"),
    ("1.19", "sculk"),
    ("1.17", "amethyst_block"),
    ("1.16", "crimson_nylium"),
    ("1.13", "prismarine"),
    ("1.10", "magma"),
    ("1.9", "end_stone_bricks"),
];

pub fn fnv_hash(text: &str) -> usize {
    let mut value: u32 = 2166136261;
    for byte in text.as_bytes() {
        value = (value ^ (*byte as u32)).wrapping_mul(16777619);
    }
    value = (value ^ (value >> 15)).wrapping_mul(2246822519);
    (value ^ (value >> 13)) as usize
}

pub fn find_block(id: &str) -> Option<BlockDef> {
    BLOCK_CATALOG.iter().copied().find(|b| b.id == id)
}

pub fn automatic_block(id: &str, game_version: &str) -> BlockDef {
    if let Some(block_id) = era_of(game_version, ERA_BLOCKS)
        && let Some(block) = find_block(block_id)
    {
        return block;
    }
    BLOCK_CATALOG
        .get(fnv_hash(id) % BLOCK_CATALOG.len())
        .copied()
        .unwrap_or(GRASS)
}

pub fn block_for(id: &str, game_version: &str, chosen: Option<&str>) -> BlockDef {
    if let Some(custom) = chosen
        && let Some(block) = find_block(custom)
    {
        return block;
    }
    automatic_block(id, game_version)
}
