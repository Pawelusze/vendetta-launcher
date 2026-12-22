class Cooldown {
  readonly #lastRun = new Map<string, number>();

  constructor(private readonly milliseconds: number) {}

  allow(action: string): boolean {
    const now = performance.now();
    if (now - (this.#lastRun.get(action) ?? -Infinity) < this.milliseconds) return false;
    this.#lastRun.set(action, now);
    return true;
  }

  reset(action: string) {
    this.#lastRun.delete(action);
  }
}

export const actions = new Cooldown(600);
