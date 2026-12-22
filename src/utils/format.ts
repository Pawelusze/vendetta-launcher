import { currentLocale } from "../i18n/translate.svelte";

const compactFmt = {
  en: new Intl.NumberFormat("en-US", { notation: "compact", maximumFractionDigits: 1 }),
  pl: new Intl.NumberFormat("pl-PL", { notation: "compact", maximumFractionDigits: 1 }),
};

const clockFmt = {
  en: new Intl.DateTimeFormat("en-GB", { hour: "2-digit", minute: "2-digit", second: "2-digit" }),
  pl: new Intl.DateTimeFormat("pl-PL", { hour: "2-digit", minute: "2-digit", second: "2-digit" }),
};

const decimalFmt = {
  en: new Intl.NumberFormat("en-GB", { maximumFractionDigits: 1 }),
  pl: new Intl.NumberFormat("pl-PL", { maximumFractionDigits: 1 }),
};

const gbFmt = {
  en: new Intl.NumberFormat("en-GB", { maximumFractionDigits: 2 }),
  pl: new Intl.NumberFormat("pl-PL", { maximumFractionDigits: 2 }),
};

export const compactNumber = (value: number): string => compactFmt[currentLocale()].format(value);

export const clockTime = (timestamp: number): string => clockFmt[currentLocale()].format(timestamp);

export const decimal = (value: number): string => decimalFmt[currentLocale()].format(value);

export const gigabytes = (megabytes: number): string => gbFmt[currentLocale()].format(megabytes / 1024);

const SECOND_MS = 1000;
const MINUTE_MS = 60 * SECOND_MS;
const HOUR_MS = 60 * MINUTE_MS;

export const playTime = (elapsed: number): string => {
  const hours = Math.floor(elapsed / HOUR_MS);
  const minutes = Math.floor(elapsed / MINUTE_MS);
  if (hours > 0) return `${hours}h ${minutes % 60}m`;
  const seconds = Math.floor(elapsed / SECOND_MS);
  return minutes > 0 ? `${minutes}m ${seconds % 60}s` : `${seconds}s`;
};

export const untilNextChange = (elapsed: number): number => {
  const step = elapsed < HOUR_MS ? SECOND_MS : MINUTE_MS;
  return step - (elapsed % step);
};
