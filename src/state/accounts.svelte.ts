import { api, type Accounts } from "../ipc/api";
import { actions } from "../utils/cooldown";
import { notices } from "./notices.svelte";

class AccountsState {
  list = $state<Accounts>({ entries: [], active: null });
  signingIn = $state(false);

  active = $derived(this.list.entries.find((entry) => entry.id === this.list.active) ?? null);

  async signIn(): Promise<boolean> {
    if (!actions.allow("signIn")) return false;
    this.signingIn = true;
    const signedIn = await this.#apply(() => api.signIn());
    this.signingIn = false;
    return signedIn;
  }

  cancelSignIn() {
    void api.cancelSignIn();
  }

  async importPrism() {
    if (actions.allow("prism")) await this.#apply(() => api.importPrismAccount());
  }

  async addDemo(name: string) {
    if (actions.allow("demo")) await this.#apply(() => api.addDemoProfile(name));
  }

  async rename(id: string, name: string) {
    await this.#apply(() => api.renameAccount(id, name));
  }

  async select(id: string) {
    await this.#apply(() => api.selectAccount(id));
  }

  async signOut(id: string) {
    await this.#apply(() => api.signOut(id));
  }

  async #apply(operation: () => Promise<Accounts>): Promise<boolean> {
    const accounts = await notices.attempt(operation);
    if (accounts) this.list = accounts;
    return accounts !== undefined;
  }
}

export const accounts = new AccountsState();
