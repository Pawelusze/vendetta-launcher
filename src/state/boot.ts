import { api } from "../ipc/api";
import { backgroundFor, defaultBackground } from "../render/art";
import { glassRenderer } from "../render/glass";
import { accounts } from "./accounts.svelte";
import { content } from "./content.svelte";
import { instances } from "./instances.svelte";
import { settings } from "./settings.svelte";

export async function boot() {
  const [, , snapshot, current, memoryAdvice] = await Promise.all([
    api.onTaskState((event) => instances.applyTask(event)),
    api.onContentProgress(({ projectId, done, total }) => content.reportProgress(projectId, done, total)),
    api.snapshot(),
    api.getSettings(),
    api.memoryAdvice(),
  ]);
  accounts.list = snapshot.accounts;
  instances.load(snapshot.instances, snapshot.selectedInstance, snapshot.tasks);
  settings.load(current, memoryAdvice);

  const selected = instances.selected;
  const art = selected ? backgroundFor(selected.gameVersion, selected.background) : defaultBackground;
  glassRenderer.prefetch(art);
}
