import type { Failure } from "../ipc/api";
import { describeFailure, isSilent } from "../i18n/describe";
import { t } from "../i18n/translate.svelte";
import { ui } from "./ui.svelte";

interface NoticeAction {
  label: string;
  run: () => void;
}

interface Notice {
  message: string;
  action?: NoticeAction;
}

class Notices {
  current = $state<Notice | null>(null);

  show(message: string, action?: NoticeAction) {
    this.current = { message, action };
  }

  dismiss() {
    this.current = null;
  }

  fail(failure: Failure, action?: NoticeAction) {
    if (isSilent(failure)) return;
    const settingsAction =
      failure.code === "authNotConfigured" ? { label: t("notice.settings"), run: () => (ui.settingsOpen = true) } : undefined;
    this.show(describeFailure(failure), action ?? settingsAction);
  }

  async attempt<T>(operation: () => Promise<T>): Promise<T | undefined> {
    try {
      return await operation();
    } catch (error) {
      this.fail(error as Failure);
      return undefined;
    }
  }
}

export const notices = new Notices();
