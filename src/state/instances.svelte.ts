import {
  api,
  type CopyPart,
  type Failure,
  type Hooks,
  type Instance,
  type Loader,
  type LoaderKind,
  type TaskEvent,
  type TaskState,
  type VersionCatalog,
} from "../ipc/api";
import { describeFailure } from "../i18n/describe";
import { t } from "../i18n/translate.svelte";
import { actions } from "../utils/cooldown";
import { accounts } from "./accounts.svelte";
import { notices } from "./notices.svelte";
import { settings } from "./settings.svelte";
import { ui } from "./ui.svelte";

const IDLE: TaskState = { phase: "idle" };

class InstancesState {
  list = $state.raw<Instance[]>([]);
  selectedId = $state<string | null>(null);
  catalog = $state.raw<VersionCatalog | null>(null);
  tasks = $state<Record<string, TaskState>>({});
  #catalogPending: Promise<void> | null = null;

  selected = $derived(this.list.find((instance) => instance.id === this.selectedId) ?? this.list[0] ?? null);

  load(list: Instance[], selectedId: string | null, tasks: Record<string, TaskState>) {
    this.list = list;
    this.selectedId = selectedId;
    this.tasks = tasks;
  }

  ensureCatalog() {
    if (this.catalog || this.#catalogPending) return;
    void this.loadCatalog();
  }

  async loadCatalog() {
    if (this.#catalogPending) return this.#catalogPending;
    this.#catalogPending = (async () => {
      try {
        this.catalog = await api.listVersions();
      } catch (error) {
        notices.fail(error as Failure, { label: t("common.retry"), run: () => void this.loadCatalog() });
      } finally {
        this.#catalogPending = null;
      }
    })();
    return this.#catalogPending;
  }

  taskOf(id: string): TaskState {
    return this.tasks[id] ?? IDLE;
  }

  isBusy(id: string): boolean {
    const phase = this.taskOf(id).phase;
    return phase !== "idle" && phase !== "failed";
  }

  progressOf(id: string): number | null {
    const task = this.taskOf(id);
    if (task.phase !== "downloading" || task.total === 0) return null;
    return Math.min(1, task.done / task.total);
  }

  select(id: string) {
    if (this.selectedId === id) return;
    this.selectedId = id;
    void notices.attempt(() => api.selectInstance(id));
  }

  showHome(id: string) {
    this.select(id);
    ui.view = "home";
  }

  add(created: Instance) {
    this.list = [created, ...this.list.filter((instance) => instance.id !== created.id)];
  }

  replace(updated: Instance) {
    this.list = this.list.map((instance) => (instance.id === updated.id ? updated : instance));
  }

  async create(name: string, gameVersion: string, loader: LoaderKind | null): Promise<boolean> {
    if (!actions.allow("create")) return false;
    const created = await notices.attempt(() => api.createInstance(name, gameVersion, loader));
    if (!created) return false;
    this.add(created);
    this.showHome(created.id);
    ui.creating = false;
    return true;
  }

  async rename(id: string, name: string) {
    await this.#update(() => api.renameInstance(id, name));
  }

  async setMemory(id: string, megabytes: number | null) {
    await this.#update(() => api.setInstanceMemory(id, megabytes));
  }

  async setLook(id: string, block: string | null, background: string | null) {
    await this.#update(() => api.setInstanceLook(id, block, background));
  }

  async saveNotes(id: string, notes: string) {
    await this.#update(() => api.setInstanceNotes(id, notes));
  }

  async saveHooks(id: string, hooks: Hooks) {
    await this.#update(() => api.setInstanceHooks(id, hooks));
  }

  async changeVersions(id: string, gameVersion: string, loader: Loader | null, lwjgl: string | null) {
    await this.#update(() => api.changeVersions(id, gameVersion, loader, lwjgl));
  }

  async remove(id: string) {
    const removed = await notices.attempt(() => api.deleteInstance(id).then(() => true));
    if (!removed) return;
    this.list = this.list.filter((instance) => instance.id !== id);
    ui.drawer = false;
  }

  openDirectory(id: string) {
    void notices.attempt(() => api.openInstanceDir(id));
  }

  async duplicate(id: string, name: string, parts: CopyPart[]) {
    if (!actions.allow(`duplicate:${id}`)) return;
    ui.duplicating = null;
    const created = await notices.attempt(() => api.duplicateInstance(id, name, parts));
    if (!created) return;
    this.add(created);
    this.select(created.id);
  }

  async importArchive(path: string) {
    if (!actions.allow(`import:${path}`)) return;
    const created = await notices.attempt(() => api.importInstance(path));
    if (!created) return;
    this.add(created);
    ui.creating = false;
    ui.view = "home";
    this.select(created.id);
  }

  export(id: string, format: "zip" | "mrpack") {
    if (actions.allow(`export:${id}`)) void notices.attempt(() => api.exportInstance(id, format));
  }

  async play(id: string) {
    if (!actions.allow(`play:${id}`) || this.isBusy(id) || accounts.signingIn) return;
    if (!accounts.active) {
      ui.profilesOpen = true;
      return;
    }
    notices.dismiss();
    const started = await notices.attempt(() => api.play(id).then(() => true));
    if (started && settings.current.openConsole) void notices.attempt(() => api.openConsole(id));
  }

  cancel(id: string) {
    void api.cancelTask(id);
  }

  applyTask({ instance, state }: TaskEvent) {
    if (state.phase === "idle") delete this.tasks[instance];
    else this.tasks[instance] = state;
    if (state.phase === "idle" || state.phase === "running" || state.phase === "failed") void this.#refresh();
    if (state.phase !== "failed") return;
    if (state.failure.code === "incompatibleMods") {
      ui.incompatible = { instance, names: state.failure.detail.split("\n").filter(Boolean) };
      return;
    }
    notices.show(
      describeFailure(state.failure),
      state.failure.code === "gameCrashed"
        ? { label: t("notice.showLogs"), run: () => void api.revealGameLog(instance) }
        : undefined,
    );
  }

  async #refresh() {
    const list = await notices.attempt(() => api.listInstances());
    if (!list) return;
    this.list = list;
    for (const id of Object.keys(this.tasks)) {
      if (!list.some((instance) => instance.id === id)) delete this.tasks[id];
    }
  }

  async #update(operation: () => Promise<Instance>) {
    const updated = await notices.attempt(operation);
    if (updated) this.replace(updated);
  }
}

export const instances = new InstancesState();
