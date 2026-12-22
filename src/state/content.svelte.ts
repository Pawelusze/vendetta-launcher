import { api, type ContentItem, type Instance } from "../ipc/api";
import { actions } from "../utils/cooldown";
import { instances } from "./instances.svelte";
import { notices } from "./notices.svelte";
import { ui } from "./ui.svelte";

class ContentState {
  items = $state<ContentItem[]>([]);
  installing = $state<string[]>([]);
  progress = $state<Record<string, number>>({});
  readonly #pendingToggles = new Map<string, boolean>();
  #loadedFor: string | null = null;

  constructor() {
    $effect.root(() => {
      $effect(() => {
        const instance = instances.selected;
        if (!instance) {
          this.items = [];
          this.#loadedFor = null;
          return;
        }
        // Only scan mods/packs folders on disk when the drawer is actually open.
        if (!ui.drawer) return;
        void this.refresh();
      });
    });
  }

  async refresh() {
    const instance = instances.selected;
    if (!instance) {
      this.items = [];
      this.#loadedFor = null;
      return;
    }
    const items = await notices.attempt(() => api.instanceContent(instance.id));
    if (items && instance.id === instances.selected?.id) {
      this.items = items;
      this.#loadedFor = instance.id;
    }
  }

  isInstalling(projectId: string): boolean {
    return this.installing.includes(projectId);
  }

  progressOf(projectId: string): number | null {
    return this.progress[projectId] ?? null;
  }

  reportProgress(projectId: string, done: number, total: number) {
    if (!this.isInstalling(projectId) || total <= 0) return;
    this.progress = { ...this.progress, [projectId]: Math.min(1, done / total) };
  }

  toggle(item: ContentItem) {
    const instance = instances.selected;
    if (!instance) return;
    const writing = this.#pendingToggles.has(item.file);
    if (!writing) this.#pendingToggles.set(item.file, item.enabled);
    item.enabled = !item.enabled;
    if (!writing) void this.#flushToggle(instance.id, item);
  }

  async remove(item: ContentItem) {
    const instance = instances.selected;
    if (!instance || !actions.allow(`remove:${item.file}`)) return;
    const updated = await notices.attempt(() => api.removeContent(instance.id, item.file));
    if (!updated) return;
    instances.replace(updated);
    this.items = this.items.filter((entry) => entry.file !== item.file);
  }

  async importFiles(target: Instance, paths: string[]): Promise<number> {
    if (paths.length === 0) return 0;
    const count = await notices.attempt(() => api.importContent(target.id, paths));
    if (count && target.id === instances.selected?.id) {
      if (ui.drawer) await this.refresh();
      else this.#loadedFor = null;
    }
    return count ?? 0;
  }

  async install(target: Instance, projectId: string, versionId: string | null = null) {
    if (!actions.allow(`install:${projectId}`)) return;
    this.installing = [...this.installing, projectId];
    const updated = await notices.attempt(() => api.installContent(target.id, projectId, versionId));
    this.installing = this.installing.filter((id) => id !== projectId);
    const { [projectId]: _, ...rest } = this.progress;
    this.progress = rest;
    if (updated) instances.replace(updated);
  }

  async installPack(projectId: string, versionId: string) {
    if (!actions.allow(`pack:${projectId}`)) return;
    this.installing = [...this.installing, projectId];
    const created = await notices.attempt(() => api.installPack(projectId, versionId));
    this.installing = this.installing.filter((id) => id !== projectId);
    if (!created) return;
    instances.add(created);
    instances.showHome(created.id);
  }

  async update(instance: string, file: string, versionId: string): Promise<boolean> {
    if (!actions.allow(`update:${file}`)) return false;
    const updated = await notices.attempt(() => api.updateContent(instance, file, versionId));
    if (!updated) return false;
    instances.replace(updated);
    return true;
  }

  async disableIncompatibleAndPlay() {
    const report = ui.incompatible;
    ui.incompatible = null;
    if (!report) return;
    if (instances.selectedId !== report.instance) {
      instances.select(report.instance);
    }
    if (this.#loadedFor !== report.instance) {
      await this.refresh();
    }
    const wanted = new Set(report.names.map((name) => name.toLowerCase()));
    const offenders = this.items.filter(
      (item) => item.kind === "mod" && item.enabled && wanted.has(item.title.toLowerCase()),
    );
    for (const item of offenders) {
      const disabled = await notices.attempt(() =>
        api.setContentEnabled(report.instance, item.file, false).then(() => true),
      );
      if (disabled) item.enabled = false;
    }
    actions.reset(`play:${report.instance}`);
    await instances.play(report.instance);
  }

  async #flushToggle(id: string, item: ContentItem) {
    let onDisk = this.#pendingToggles.get(item.file) ?? item.enabled;
    while (onDisk !== item.enabled) {
      const wanted = item.enabled;
      const written = await notices.attempt(() => api.setContentEnabled(id, item.file, wanted).then(() => true));
      if (!written) {
        item.enabled = onDisk;
        break;
      }
      onDisk = wanted;
    }
    this.#pendingToggles.delete(item.file);
  }
}

export const content = new ContentState();
