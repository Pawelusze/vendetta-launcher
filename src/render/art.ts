import anniversary from "../assets/backgrounds/anniversary.webp";
import chaosCubed from "../assets/backgrounds/chaos-cubed.webp";
import chaseTheSkies from "../assets/backgrounds/chase-the-skies.webp";
import deepFreeze from "../assets/backgrounds/deep-freeze.webp";
import copperAge from "../assets/backgrounds/copper-age.webp";
import gardenAwakens from "../assets/backgrounds/garden-awakens.webp";
import javaEdition from "../assets/backgrounds/java-edition.webp";
import mountsOfMayhem from "../assets/backgrounds/mounts-of-mayhem.webp";
import netherUpdate from "../assets/backgrounds/nether-update.webp";
import springToLife from "../assets/backgrounds/spring-to-life.webp";
import tinyTakeover from "../assets/backgrounds/tiny-takeover.webp";
import trickyTrials from "../assets/backgrounds/tricky-trials.webp";
import wildernessBound from "../assets/backgrounds/wilderness-bound.webp";
import { eraOf } from "../utils/versions";

const eras = [
  ["26.4", deepFreeze],
  ["26.3", wildernessBound],
  ["26.2", chaosCubed],
  ["26.1", tinyTakeover],
  ["1.21.11", mountsOfMayhem],
  ["1.21.9", copperAge],
  ["1.21.6", chaseTheSkies],
  ["1.21.5", springToLife],
  ["1.21.4", gardenAwakens],
  ["1.21", trickyTrials],
  ["1.19", anniversary],
  ["1.17", javaEdition],
  ["1.16", netherUpdate],
] as const;

export const backgrounds = [
  { key: "deep-freeze", label: "Deep Freeze", url: deepFreeze },
  { key: "wilderness-bound", label: "Wilderness Bound", url: wildernessBound },
  { key: "chaos-cubed", label: "Chaos Cubed", url: chaosCubed },
  { key: "tiny-takeover", label: "Tiny Takeover", url: tinyTakeover },
  { key: "mounts-of-mayhem", label: "Mounts of Mayhem", url: mountsOfMayhem },
  { key: "copper-age", label: "The Copper Age", url: copperAge },
  { key: "chase-the-skies", label: "Chase the Skies", url: chaseTheSkies },
  { key: "spring-to-life", label: "Spring to Life", url: springToLife },
  { key: "garden-awakens", label: "The Garden Awakens", url: gardenAwakens },
  { key: "tricky-trials", label: "Tricky Trials", url: trickyTrials },
  { key: "anniversary", label: "15 Years of Minecraft", url: anniversary },
  { key: "java-edition", label: "Java Edition", url: javaEdition },
  { key: "nether-update", label: "Nether Update", url: netherUpdate },
] as const;

export const backgroundFor = (version: string, chosen: string | null = null): string =>
  backgrounds.find((entry) => entry.key === chosen)?.url ?? eraOf(version, eras) ?? javaEdition;
export const defaultBackground = deepFreeze;
