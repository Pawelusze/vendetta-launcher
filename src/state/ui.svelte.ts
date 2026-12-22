import type { Instance } from "../ipc/api";

export type View = "home" | "discover";

interface IncompatibleReport {
  instance: string;
  names: string[];
}

class UiState {
  view = $state<View>("home");
  profilesOpen = $state(false);
  duplicating = $state<Instance | null>(null);
  incompatible = $state<IncompatibleReport | null>(null);
  #creating = $state(false);
  #drawer = $state(false);
  #settingsOpen = $state(false);

  get creating() {
    return this.#creating;
  }

  set creating(open: boolean) {
    this.#creating = open;
    if (open) this.#drawer = this.#settingsOpen = false;
  }

  get drawer() {
    return this.#drawer;
  }

  set drawer(open: boolean) {
    this.#drawer = open;
    if (open) this.#creating = this.#settingsOpen = false;
  }

  get settingsOpen() {
    return this.#settingsOpen;
  }

  set settingsOpen(open: boolean) {
    this.#settingsOpen = open;
    if (open) this.#creating = this.#drawer = false;
  }

  toggleDrawer() {
    this.drawer = !this.drawer;
  }

  discover() {
    this.view = "discover";
    this.creating = false;
  }

  closeTopmost(): boolean {
    if (this.duplicating) this.duplicating = null;
    else if (this.profilesOpen) this.profilesOpen = false;
    else if (this.drawer && !this.settingsOpen && !this.creating) this.drawer = false;
    else return false;
    return true;
  }
}

export const ui = new UiState();
