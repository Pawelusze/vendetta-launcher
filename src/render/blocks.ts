import type { Instance } from "../ipc/api";
import { eraOf } from "../utils/versions";

export type BlockStatus = "running" | "crashed";

export interface BlockDef {
  id: string;
  top: string;
  side: string;
  front?: string;
  tint?: string;
  overlay?: string;
  icon?: string;
  status?: BlockStatus;
  base?: string;
  sign?: { title: string; caption: string };
}

export const hash = (text: string): number => {
  let value = 2166136261;
  for (let index = 0; index < text.length; index += 1) {
    value = Math.imul(value ^ text.charCodeAt(index), 16777619);
  }
  value = Math.imul(value ^ (value >>> 15), 2246822519);
  return (value ^ (value >>> 13)) >>> 0;
};

const cube = (name: string): BlockDef => ({ id: name, top: name, side: name });
const pillar = (side: string, top: string): BlockDef => ({ id: side, top, side });
const biome = (name: string, tint: string): BlockDef => ({
  id: `grass:${name}`,
  top: "grass_block_top",
  side: "grass_block_side",
  overlay: "grass_block_side_overlay",
  tint,
});

export const GRASS = biome("plains", "#91bd59");

const eras: readonly (readonly [string, BlockDef | null])[] = [
  ["26.4", cube("packed_ice_bricks")],
  ["26.3", pillar("poplar_log", "poplar_log_top")],
  ["26.2", cube("sulfur")],
  ["26.1", null],
  ["1.21.10", null],
  ["1.21.9", cube("copper_block")],
  ["1.21.6", {
    id: "dried_ghast",
    top: "dried_ghast_hydration_3_top",
    side: "dried_ghast_hydration_3_east",
    front: "dried_ghast_hydration_3_north",
  }],
  ["1.21.5", null],
  ["1.21.4", biome("pale_garden", "#778272")],
  ["1.21.2", null],
  ["1.21", cube("tuff_bricks")],
  ["1.20", biome("cherry_grove", "#b6db61")],
  ["1.19", biome("mangrove_swamp", "#6a7039")],
  ["1.18", biome("meadow", "#83bb6d")],
  ["1.17", cube("amethyst_block")],
  ["1.16", pillar("crimson_nylium_side", "crimson_nylium")],
  ["1.15", { id: "bee_nest", top: "bee_nest_top", side: "bee_nest_side", front: "bee_nest_front" }],
  ["1.14", pillar("barrel_side", "barrel_top")],
  ["1.13", cube("brain_coral_block")],
  ["1.12", cube("white_glazed_terracotta")],
  ["1.11", null],
  ["1.10", cube("magma")],
  ["1.9", cube("end_stone_bricks")],
  ["1.8", cube("prismarine")],
  ["1.7", pillar("podzol_side", "podzol_top")],
  ["1.6", pillar("hay_block_side", "hay_block_top")],
  ["1.5", pillar("quartz_block_side", "quartz_block_top")],
];

const pool: readonly BlockDef[] = [
  GRASS,
  cube("dirt"),
  cube("end_stone"),
  cube("stone"),
  cube("cobblestone"),
  cube("oak_planks"),
  cube("netherrack"),
  cube("soul_sand"),
  cube("sand"),
  cube("gravel"),
  cube("obsidian"),
  cube("bricks"),
  cube("mossy_cobblestone"),
  cube("terracotta"),
  cube("clay"),
  cube("glowstone"),
  cube("blackstone"),
  pillar("deepslate", "deepslate_top"),
  pillar("sandstone", "sandstone_top"),
  pillar("oak_log", "oak_log_top"),
  pillar("pumpkin_side", "pumpkin_top"),
  pillar("melon_side", "melon_top"),
  pillar("tnt_side", "tnt_top"),
  pillar("mycelium_side", "mycelium_top"),
  pillar("basalt_side", "basalt_top"),
  { id: "crafting_table", top: "crafting_table_top", side: "crafting_table_side", front: "crafting_table_front" },
];

const extras: readonly BlockDef[] = [
  cube("diamond_block"),
  cube("emerald_block"),
  cube("gold_block"),
  cube("iron_block"),
  cube("lapis_block"),
  cube("redstone_block"),
  cube("coal_block"),
  cube("netherite_block"),
  cube("raw_gold_block"),
  cube("moss_block"),
  cube("mud_bricks"),
  cube("packed_mud"),
  cube("calcite"),
  cube("snow_bricks"),
  cube("chiseled_packed_ice"),
  cube("polished_calcite"),
  cube("polished_calcite_bricks"),
  { id: "brittle_ice", top: "brittle_ice_0", side: "brittle_ice_0" },
  pillar("calcite_pillar_side", "calcite_pillar_top"),
  cube("sculk"),
  cube("cherry_planks"),
  cube("bamboo_planks"),
  cube("nether_bricks"),
  cube("purpur_block"),
  cube("shroomlight"),
  cube("crying_obsidian"),
  cube("ice"),
  cube("blue_ice"),
  cube("snow"),
  cube("sponge"),
  cube("slime_block"),
  cube("note_block"),
  pillar("bookshelf", "oak_planks"),
  pillar("jukebox_side", "jukebox_top"),
  pillar("target_side", "target_top"),
  pillar("ancient_debris_side", "ancient_debris_top"),
  pillar("warped_nylium_side", "warped_nylium"),
  pillar("ochre_froglight_side", "ochre_froglight_top"),
  pillar("verdant_froglight_side", "verdant_froglight_top"),
  pillar("pearlescent_froglight_side", "pearlescent_froglight_top"),
  { id: "furnace", top: "furnace_top", side: "furnace_side", front: "furnace_front" },
  { id: "smithing_table", top: "smithing_table_top", side: "smithing_table_side", front: "smithing_table_front" },
  { id: "fletching_table", top: "fletching_table_top", side: "fletching_table_side", front: "fletching_table_front" },
];

const titled = (text: string): string =>
  text
    .split("_")
    .map((word) => word.charAt(0).toUpperCase() + word.slice(1))
    .join(" ");

export const blockName = ({ id }: BlockDef): string =>
  id.startsWith("grass:") ? `${titled(id.slice(6))} Grass` : titled(id.replace(/_side$/, ""));

export const blockCatalog: readonly BlockDef[] = [
  ...new Map(
    [...eras.flatMap(([, block]) => (block ? [block] : [])), ...pool, ...extras].map((block) => [block.id, block]),
  ).values(),
].sort((first, second) => blockName(first).localeCompare(blockName(second)));

export const seededBlock = (seed: string): BlockDef => pool[hash(seed) % pool.length] ?? GRASS;

export const automaticBlock = (id: string, gameVersion: string): BlockDef =>
  eraOf(gameVersion, eras) ?? pool[hash(id) % pool.length] ?? GRASS;

export const blockFor = (
  instance: Pick<Instance, "id" | "name" | "gameVersion" | "icon" | "pack" | "block">,
  status?: BlockStatus,
): BlockDef => {
  const plain =
    blockCatalog.find((block) => block.id === instance.block) ?? automaticBlock(instance.id, instance.gameVersion);
  const icon = instance.pack ? instance.icon : null;
  const sign = { title: instance.name, caption: `Minecraft ${instance.gameVersion}` };
  const framed = icon ? { ...plain, id: `${plain.id}@${icon}`, icon } : plain;
  const block = { ...framed, id: `${framed.id}~${sign.title}|${sign.caption}`, sign };
  return status ? { ...block, id: `${block.id}#${status}`, status, base: block.id } : block;
};
