import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  Accounts,
  CategoryTag,
  Compatibility,
  ConsoleBatch,
  ConsoleLine,
  ContentItem,
  ContentKind,
  ContentProgress,
  ContentUpdate,
  CopyPart,
  DroppedKind,
  GlobalSettings,
  Hooks,
  Instance,
  Loader,
  LoaderKind,
  LwjglVersions,
  MemoryAdvice,
  PackEntry,
  ProcessSample,
  ProjectDetails,
  Screenshot,
  SearchPage,
  SearchQuery,
  Snapshot,
  TaskEvent,
  VersionCatalog,
  World,
} from "./types";

export type * from "./types";

export const api = {
  snapshot: () => invoke<Snapshot>("snapshot"),
  revealWindow: () => invoke<void>("reveal_window"),
  instancesPath: () => invoke<string>("instances_path"),
  openInstancesDir: () => invoke<void>("open_instances_dir"),
  getSettings: () => invoke<GlobalSettings>("get_settings"),
  memoryAdvice: () => invoke<MemoryAdvice>("memory_advice"),
  saveSettings: (settings: GlobalSettings) => invoke<GlobalSettings>("save_settings", { settings }),
  completeSetup: () => invoke<GlobalSettings>("complete_setup"),
  appVersion: () => invoke<string>("app_version"),
  openMicrosoftSetup: () => invoke<void>("open_microsoft_setup"),
  listVersions: () => invoke<VersionCatalog>("list_versions"),
  listInstances: () => invoke<Instance[]>("list_instances"),
  selectInstance: (id: string) => invoke<void>("select_instance", { id }),
  createInstance: (name: string, gameVersion: string, loader: LoaderKind | null) =>
    invoke<Instance>("create_instance", { name, gameVersion, loader }),
  renameInstance: (id: string, name: string) => invoke<Instance>("rename_instance", { id, name }),
  setInstanceMemory: (id: string, megabytes: number | null) =>
    invoke<Instance>("set_instance_memory", { id, megabytes }),
  setInstanceLook: (id: string, block: string | null, background: string | null) =>
    invoke<Instance>("set_instance_look", { id, block, background }),
  packContents: (versionId: string) => invoke<PackEntry[]>("pack_contents", { versionId }),
  loaderVersions: (kind: LoaderKind, gameVersion: string) =>
    invoke<string[]>("loader_versions", { kind, gameVersion }),
  lwjglVersions: (gameVersion: string) => invoke<LwjglVersions>("lwjgl_versions", { gameVersion }),
  checkCompatibility: (id: string, gameVersion: string, loader: LoaderKind | null) =>
    invoke<Compatibility>("check_compatibility", { id, gameVersion, loader }),
  changeVersions: (id: string, gameVersion: string, loader: Loader | null, lwjgl: string | null) =>
    invoke<Instance>("change_versions", { id, gameVersion, loader, lwjgl }),
  processSample: (instance: string) => invoke<ProcessSample | null>("process_sample", { instance }),
  deleteInstance: (id: string) => invoke<void>("delete_instance", { id }),
  openInstanceDir: (id: string) => invoke<void>("open_instance_dir", { id }),
  instanceContent: (id: string) => invoke<ContentItem[]>("instance_content", { id }),
  setContentEnabled: (id: string, file: string, enabled: boolean) =>
    invoke<void>("set_content_enabled", { id, file, enabled }),
  removeContent: (id: string, file: string) => invoke<Instance>("remove_content", { id, file }),
  searchProjects: (query: SearchQuery) => invoke<SearchPage>("search_projects", { query }),
  projectDetails: (id: string) => invoke<ProjectDetails>("project_details", { id }),
  installPack: (projectId: string, versionId: string) =>
    invoke<Instance>("install_pack", { projectId, versionId }),
  installContent: (instance: string, projectId: string, versionId: string | null) =>
    invoke<Instance>("install_content", { instance, projectId, versionId }),
  signIn: () => invoke<Accounts>("sign_in"),
  prismProfile: () => invoke<string | null>("prism_profile"),
  importPrismAccount: () => invoke<Accounts>("import_prism_account"),
  instanceWorlds: (id: string) => invoke<World[]>("instance_worlds", { id }),
  instanceScreenshots: (id: string) => invoke<Screenshot[]>("instance_screenshots", { id }),
  openLibraryItem: (id: string, folder: "saves" | "screenshots", name: string) =>
    invoke<void>("open_library_item", { id, folder, name }),
  trashLibraryItem: (id: string, folder: "saves" | "screenshots", name: string) =>
    invoke<void>("trash_library_item", { id, folder, name }),
  setInstanceNotes: (id: string, notes: string) => invoke<Instance>("set_instance_notes", { id, notes }),
  setInstanceHooks: (id: string, hooks: Hooks) => invoke<Instance>("set_instance_hooks", { id, hooks }),
  duplicateInstance: (id: string, name: string, parts: CopyPart[]) =>
    invoke<Instance>("duplicate_instance", { id, name, parts }),
  exportInstance: (id: string, format: "zip" | "mrpack") => invoke<void>("export_instance", { id, format }),
  importInstance: (path: string) => invoke<Instance>("import_instance", { path }),
  contentUpdates: (instance: string) => invoke<ContentUpdate[]>("content_updates", { instance }),
  updateContent: (instance: string, file: string, versionId: string) =>
    invoke<Instance>("update_content", { instance, file, versionId }),
  openModrinthProject: (projectId: string) => invoke<void>("open_modrinth_project", { projectId }),
  revealContent: (instance: string, file: string) => invoke<void>("reveal_content", { instance, file }),
  openCurseforge: (kind: ContentKind) => invoke<void>("open_curseforge", { kind }),
  contentCategories: () => invoke<CategoryTag[]>("content_categories"),
  classifyFiles: (paths: string[]) => invoke<DroppedKind[]>("classify_files", { paths }),
  importContent: (instance: string, paths: string[]) => invoke<number>("import_content", { instance, paths }),
  onContentProgress: (handler: (progress: ContentProgress) => void): Promise<UnlistenFn> =>
    listen<ContentProgress>("content-progress", (event) => handler(event.payload)),
  contentRequirements: (instance: string) =>
    invoke<Record<string, string[]>>("content_requirements", { instance }),
  renameAccount: (id: string, name: string) => invoke<Accounts>("rename_account", { id, name }),
  addDemoProfile: (name: string) => invoke<Accounts>("add_demo_profile", { name }),
  gameFont: () => invoke<string>("game_font"),
  gameTextures: (names: string[]) => invoke<ArrayBuffer>("game_textures", { names }),
  skinTexture: (url: string) => invoke<ArrayBuffer>("skin_texture", { url }),
  cancelSignIn: () => invoke<void>("cancel_sign_in"),
  selectAccount: (id: string) => invoke<Accounts>("select_account", { id }),
  signOut: (id: string) => invoke<Accounts>("sign_out", { id }),
  play: (id: string) => invoke<void>("play", { id }),
  cancelTask: (id: string) => invoke<void>("cancel_task", { id }),
  revealGameLog: (id: string) => invoke<void>("reveal_game_log", { id }),
  onSettings: (handler: (settings: GlobalSettings) => void): Promise<UnlistenFn> =>
    listen<GlobalSettings>("settings-changed", (event) => handler(event.payload)),
  openConsole: (instance: string) => invoke<void>("open_console", { instance }),
  consoleTarget: () => invoke<string | null>("console_target"),
  consoleLines: (instance: string) => invoke<ConsoleLine[]>("console_lines", { instance }),
  clearConsole: (instance: string) => invoke<void>("clear_console", { instance }),
  onConsoleLines: (handler: (batch: ConsoleBatch) => void): Promise<UnlistenFn> =>
    listen<ConsoleBatch>("console-lines", (event) => handler(event.payload)),
  onConsoleTarget: (handler: (instance: string) => void): Promise<UnlistenFn> =>
    listen<string>("console-target", (event) => handler(event.payload)),
  onTaskState: (handler: (event: TaskEvent) => void): Promise<UnlistenFn> =>
    listen<TaskEvent>("task-state", (event) => handler(event.payload)),
};
