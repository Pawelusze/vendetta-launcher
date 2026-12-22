import type { Account, Failure, TaskState } from "../ipc/api";
import { hasMessage, t } from "./translate.svelte";

export const describeFailure = (failure: Failure): string => {
  const key = `error.${failure.code}`;
  return hasMessage(key) ? t(key) : t("error.generic");
};

export const isSilent = (failure: Failure): boolean => failure.code === "authCancelled";

export const taskLabel = (task: TaskState, progress: number | null): string => {
  switch (task.phase) {
    case "preparing":
      return t("task.preparing");
    case "downloading":
      return `${Math.floor((progress ?? 0) * 100)}%`;
    case "starting":
      return t("task.starting");
    case "running":
      return t("task.running");
    default:
      return "";
  }
};

export const loaderNames = {
  fabric: "Fabric",
  quilt: "Quilt",
  neoforge: "NeoForge",
  forge: "Forge",
} as const;

export const accountKind = (account: Account): string => (account.demo ? "Cracked" : "Microsoft");
