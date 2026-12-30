import table from "../../../../../plugins/nightshift/lib/model-colours.tsv?raw";

/** A family's colour, as the plugin's own receipts timeline draws it. */
interface ColourRule {
  readonly family: string;
  readonly colour: string;
}

const DEFAULT_FAMILY = "default";

const RULES: readonly ColourRule[] = table
  .split("\n")
  .map((line) => line.trim())
  .filter((line) => line !== "" && !line.startsWith("#"))
  .map((line) => {
    const [family = "", colour = ""] = line.split("\t");
    return { family: family.toLowerCase(), colour };
  })
  .filter((rule) => rule.family !== "" && rule.colour !== "");

const FALLBACK = RULES.find((rule) => rule.family === DEFAULT_FAMILY)?.colour ?? "#6B7280";

/** The colour of a model's family: the longest family name the model's name holds, else the default. */
export const modelColourOf = (model: string): string => {
  const name = model.toLowerCase();
  let best: ColourRule | undefined;
  for (const rule of RULES) {
    if (rule.family === DEFAULT_FAMILY || !name.includes(rule.family)) continue;
    if (best === undefined || rule.family.length > best.family.length) best = rule;
  }
  return best?.colour ?? FALLBACK;
};

const NOT_RECORDED = new Set(["", "-", "unknown", "<synthetic>"]);
const VERSION_PART = /^\d+(?:\.\d+)*$/;
/** The day a model was released, which some ids carry after the version. */
const RELEASE_DAY = /^20\d{6}$/;
const ACRONYM_LENGTH = 3;
const VENDOR_PREFIX = /^claude-/;

const oneNameOf = (model: string): string | null => {
  // A record may write the model as `host/model`; a model named only by its host is none recorded.
  const [host, named] = model.trim().toLowerCase().split("/", 2);
  const raw = named ?? host ?? "";
  if (NOT_RECORDED.has(raw) || (named !== undefined && named === host)) return null;
  const [family = raw, ...rest] = raw.replace(VENDOR_PREFIX, "").split(/[-_\s]+/);
  const version: string[] = [];
  for (const part of rest) {
    if (!VERSION_PART.test(part) || RELEASE_DAY.test(part)) break;
    version.push(part);
  }
  const shown = family.length <= ACRONYM_LENGTH ? family.toUpperCase() : `${family.charAt(0).toUpperCase()}${family.slice(1)}`;
  return version.length === 0 ? shown : `${shown} ${version.join(".")}`;
};

/**
 * A model as a person names it: its family and version, so the spellings one model goes by read as
 * one. `claude-opus-5-5` is Opus 5.5, `grok-4.7-xhigh` and `Grok-4.7-256K-Extra-High` are both Grok
 * 4.7, `gpt-6.2-sol` is GPT 6.2, `claude-haiku-4-5-20251001` is Haiku 4.5, and `claude/opus` is Opus.
 * A session that changed its model names each, joined by `+`. Null when no model was recorded, as in
 * `claude/claude`.
 */
export const modelNameOf = (model: string): string | null => {
  const names = model.split("+").map(oneNameOf).filter((name) => name !== null);
  return names.length === 0 ? null : [...new Set(names)].join(" + ");
};
