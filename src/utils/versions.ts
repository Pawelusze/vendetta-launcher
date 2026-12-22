const parts = (version: string): number[] | null => {
  const base = version.split("-")[0] ?? "";
  if (!/^\d+(\.\d+)*$/.test(base)) return null;
  return base.split(".").map(Number);
};

const atLeast = (version: string, minimum: string): boolean => {
  const left = parts(version);
  const right = parts(minimum);
  if (!left || !right) return false;
  for (let index = 0; index < Math.max(left.length, right.length); index += 1) {
    const difference = (left[index] ?? 0) - (right[index] ?? 0);
    if (difference !== 0) return difference > 0;
  }
  return true;
};

export const eraOf = <T>(version: string, eras: readonly (readonly [string, T])[]): T | undefined =>
  eras.find(([minimum]) => atLeast(version, minimum))?.[1];
