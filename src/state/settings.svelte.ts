import { api, type GlobalSettings, type Instance, type MemoryAdvice } from "../ipc/api";
import { setLocale, t } from "../i18n/translate.svelte";
import { notices } from "./notices.svelte";

const DEFAULTS: GlobalSettings = {
  memoryAuto: true,
  memoryMb: 4096,
  jvmArgs: "",
  javaPath: "",
  msClientId: "",
  language: "pl",
  openConsole: true,
  minimizeOnLaunch: false,
  gameTheme: true,
  gameWidth: 0,
  gameHeight: 0,
};

class SettingsState {
  current = $state<GlobalSettings>({ ...DEFAULTS });
  memoryAdvice = $state<MemoryAdvice>({ standard: 4096, modpack: 6144 });

  load(current: GlobalSettings, memoryAdvice: MemoryAdvice) {
    this.current = current;
    this.memoryAdvice = memoryAdvice;
    setLocale(current.language);
  }

  memoryFor(instance: Instance): number {
    if (instance.memoryOverride !== null) return instance.memoryOverride;
    if (!this.current.memoryAuto) return this.current.memoryMb;
    return instance.pack ? this.memoryAdvice.modpack : this.memoryAdvice.standard;
  }

  async save(next: GlobalSettings): Promise<boolean> {
    const saved = await notices.attempt(() => api.saveSettings(next));
    if (!saved) return false;
    this.current = saved;
    setLocale(saved.language);
    return true;
  }

  async completeSetup() {
    const saved = await notices.attempt(() => api.completeSetup());
    if (saved) this.current = saved;
  }

  async checkForUpdates() {
    const version = await notices.attempt(() => api.appVersion());
    if (version) notices.show(t("settings.updateNotice", { version }));
  }
}

export const settings = new SettingsState();
