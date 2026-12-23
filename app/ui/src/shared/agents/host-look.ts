/** The first letters of an agent's key, for one that has no shape of its own. */
export const lettersOf = (host: string): string => `${host.slice(0, 1).toUpperCase()}${host.slice(1, 2)}`;

/** The colour an agent has wherever it is shown. */
const ACCENTS: ReadonlyMap<string, string> = new Map([
  ["claude", "#ee8434"],
  ["codex", "#2fa866"],
  ["cursor", "#3f86e0"],
  ["antigravity", "#8f63dc"],
]);
/** The hues the accents above leave free, each from and to. */
const FREE_HUES = [[48, 100], [172, 194], [288, 350]] as const;

const hashOf = (text: string): number => Array.from(text).reduce((hash, character) => Math.imul(hash ^ (character.codePointAt(0) ?? 0), 16777619) >>> 0, 2166136261);

/** An agent's colour; one not known in advance gets a hue from its key, the same every time. */
export const accentOf = (host: string): string => {
  const known = ACCENTS.get(host);
  if (known !== undefined) return known;
  let along = hashOf(host) % FREE_HUES.reduce((sum, [from, to]) => sum + to - from, 0);
  for (const [from, to] of FREE_HUES) {
    if (along < to - from) return `hsl(${String(from + along)}, 62%, 46%)`;
    along -= to - from;
  }
  return `hsl(${String(FREE_HUES[0][0])}, 62%, 46%)`;
};
