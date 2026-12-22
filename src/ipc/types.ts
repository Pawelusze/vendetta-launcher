export interface Account {
  id: string;
  name: string;
  skin: string | null;
  slim: boolean;
  demo: boolean;
}

export interface Accounts {
  entries: Account[];
  active: string | null;
}

export interface Failure {
  code: string;
  detail: string;
}

export type TaskState =
  | { phase: "idle" }
  | { phase: "preparing" }
  | { phase: "downloading"; done: number; total: number }
  | { phase: "starting" }
  | { phase: "running"; startedAt: number }
  | { phase: "failed"; failure: Failure };

export interface TaskEvent {
  instance: string;
  state: TaskState;
}

export type VersionKind = "release" | "snapshot";

export interface VersionSummary {
  id: string;
  kind: VersionKind;
}

export interface VersionCatalog {
  latest: { release: string; snapshot: string };
  versions: VersionSummary[];
}

export type LoaderKind = "fabric" | "quilt" | "neoforge" | "forge";

export interface Loader {
  kind: LoaderKind;
  version: string;
}

export type ContentKind = "mod" | "resourcepack" | "shader";

export type DroppedKind = ContentKind | "instance" | "unknown";

export interface ContentRecord {
  file: string;
  kind: ContentKind;
  projectId: string;
  versionId: string;
  title: string;
  icon: string | null;
}

export interface Instance {
  id: string;
  name: string;
  gameVersion: string;
  loader: Loader | null;
  memoryOverride: number | null;
  lwjgl: string | null;
  block: string | null;
  background: string | null;
  icon: string | null;
  pack: { projectId: string; versionId: string; versionName: string } | null;
  createdAt: number;
  lastPlayed: number | null;
  installing: boolean;
  content: ContentRecord[];
  notes: string;
  hooks: Hooks;
}

export interface Hooks {
  preLaunch: string;
  postExit: string;
  wrapper: string;
}

export type CopyPart = "worlds" | "servers" | "mods" | "textures" | "shaders" | "screenshots" | "settings";

export interface World {
  folder: string;
  modified: number;
  icon: string | null;
}

export interface Screenshot {
  name: string;
  path: string;
  modified: number;
}

export interface ContentUpdate {
  file: string;
  versionId: string;
  versionName: string;
}

export interface ContentItem {
  file: string;
  kind: ContentKind;
  title: string;
  icon: string | null;
  projectId: string | null;
  enabled: boolean;
}

export type ProjectKind = "modpack" | ContentKind;
export type SearchSort = "relevance" | "downloads" | "follows" | "newest" | "updated";

export interface SearchQuery {
  text: string;
  kind: ProjectKind;
  gameVersion: string | null;
  loader: LoaderKind | null;
  sort: SearchSort;
  offset: number;
  category?: string | null;
  side?: ModSide | null;
}

export type ModSide = "client" | "server" | "both";
export type SideSupport = "required" | "optional" | "unsupported" | "unknown";

export interface SearchHit {
  projectId: string;
  slug: string;
  title: string;
  description: string;
  author: string;
  iconUrl: string | null;
  featuredGallery: string | null;
  gallery: string[];
  color: number | null;
  downloads: number;
  clientSide: SideSupport | null;
  serverSide: SideSupport | null;
}

export interface CategoryTag {
  name: string;
  projectType: string;
  header: string;
}

export interface ContentProgress {
  projectId: string;
  done: number;
  total: number;
}

export interface SearchPage {
  hits: SearchHit[];
  totalHits: number;
}

export interface Project {
  id: string;
  slug: string;
  title: string;
  description: string;
  projectType: string;
  iconUrl: string | null;
  downloads: number;
  gallery: { url: string; featured: boolean }[];
}

export interface PackEntry {
  id: string;
  title: string;
  iconUrl: string | null;
}

export interface LwjglVersions {
  default: string | null;
  options: string[];
}

export interface Compatibility {
  compatible: number;
  unknown: number;
  blocked: string[];
}

export interface ProcessSample {
  memory: number;
  limit: number;
  cpu: number;
  uptimeMs: number;
  diskRead: number;
  diskWrite: number;
}

export interface ProjectVersion {
  id: string;
  projectId: string;
  name: string;
  versionNumber: string;
  versionType: string;
  gameVersions: string[];
  loaders: string[];
}

export interface ProjectDetails {
  project: Project;
  versions: ProjectVersion[];
}

export interface ConsoleLine {
  id: number;
  timestamp: number | null;
  time: string | null;
  level: "info" | "warn" | "error" | "debug";
  source: string;
  message: string;
}

export interface ConsoleBatch {
  instance: string;
  lines: ConsoleLine[];
}

export interface MemoryAdvice {
  standard: number;
  modpack: number;
}

export interface GlobalSettings {
  memoryAuto: boolean;
  memoryMb: number;
  jvmArgs: string;
  javaPath: string;
  msClientId: string;
  language: string;
  openConsole: boolean;
  minimizeOnLaunch: boolean;
  gameTheme: boolean;
  gameWidth: number;
  gameHeight: number;
  setupDone?: boolean;
}

export interface Snapshot {
  accounts: Accounts;
  instances: Instance[];
  selectedInstance: string | null;
  tasks: Record<string, TaskState>;
}
