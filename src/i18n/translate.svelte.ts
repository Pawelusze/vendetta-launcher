import { en } from "./en";
import { pl, type MessageKey } from "./pl";

export type { MessageKey };
type Locale = "pl" | "en";

export const languages: { value: Locale; label: string }[] = [
  { value: "pl", label: "Polski" },
  { value: "en", label: "English" },
];

const dictionaries: Record<Locale, Record<MessageKey, string>> = { pl, en };

let locale = $state<Locale>("pl");

export const currentLocale = (): Locale => locale;

export function setLocale(next: string) {
  locale = next === "en" ? "en" : "pl";
  document.documentElement.lang = locale;
}

export const hasMessage = (key: string): key is MessageKey => key in pl;

export function t(key: MessageKey, values: Record<string, string | number> = {}): string {
  let message = dictionaries[locale][key];
  for (const [name, value] of Object.entries(values)) {
    message = message.replaceAll(`{${name}}`, String(value));
  }
  return message;
}
