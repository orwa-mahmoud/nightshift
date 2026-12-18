/**
 * The context window of each model a host lists, and the vendor page it was read from.
 * A row with no token count is unknown: the id was seen, and no page stated a window.
 * An id this table does not name is also unknown. A longer id shares the row it extends
 * (`gpt-5.4-mini-high` is `gpt-5.4-mini`), so effort and fast suffixes are not rows of their own.
 */

export interface ModelWindowRow {
  readonly provider: string;
  readonly model: string;
  /** Tokens the window holds. Null when the model is known and its window is not. */
  readonly tokens: number | null;
  /** The vendor page the tokens were read from. Null when no page names this model. */
  readonly source: string | null;
}

export interface RecordedWindow {
  readonly provider: string;
  readonly model: string;
  readonly tokens: number;
  readonly source: string;
}

/** One model from an `ns hosts` listing, and whether the table records its window. */
export interface HostModelWindow {
  readonly host: string;
  readonly model: string;
  readonly status: "recorded" | "unknown" | "missing";
}

const ANTHROPIC = "https://platform.claude.com/docs/en/models/overview";

const recorded = (provider: string, model: string, tokens: number, source: string): ModelWindowRow => ({ provider, model, tokens, source });

const unknown = (provider: string, model: string, source: string | null = null): ModelWindowRow => ({ provider, model, tokens: null, source });

const openai = (model: string, tokens: number): ModelWindowRow =>
  recorded("OpenAI", model, tokens, `https://developers.openai.com/api/docs/models/${model}`);

const google = (model: string): ModelWindowRow => recorded("Google", model, 1_048_576, `https://aistudio.google.com/docs/models/${model}`);

/** The windows, one row per provider and model. */
export const MODEL_WINDOWS: readonly ModelWindowRow[] = [
  recorded("Anthropic", "claude-fable-5", 1_000_000, ANTHROPIC),
  recorded("Anthropic", "claude-fable-5-1", 1_000_000, ANTHROPIC),
  recorded("Anthropic", "claude-fable-5-2", 1_000_000, ANTHROPIC),
  recorded("Anthropic", "claude-haiku-5-5", 1_000_000, ANTHROPIC),
  recorded("Anthropic", "claude-opus-4-7", 1_000_000, ANTHROPIC),
  recorded("Anthropic", "claude-opus-4-8", 1_000_000, ANTHROPIC),
  recorded("Anthropic", "claude-opus-5", 1_000_000, ANTHROPIC),
  recorded("Anthropic", "claude-opus-5-5", 1_000_000, ANTHROPIC),
  recorded("Anthropic", "claude-sonnet-5", 1_000_000, ANTHROPIC),
  recorded("Anthropic", "claude-sonnet-5-5", 1_000_000, ANTHROPIC),
  recorded("Anthropic", "claude-4-sonnet", 200_000, ANTHROPIC),
  recorded("Anthropic", "claude-4.5-opus", 200_000, ANTHROPIC),
  recorded("Anthropic", "claude-4.6-opus", 1_000_000, ANTHROPIC),
  recorded("Anthropic", "claude-4.6-sonnet", 1_000_000, ANTHROPIC),
  recorded("DeepSeek", "deepseek-v41-flash-1017", 1_000_000, "https://api-docs.deepseek.com/quick_start/pricing"),
  google("gemini-3.5-flash"),
  google("gemini-3.8-flash"),
  google("gemini-4-argon"),
  google("gemini-4-carbon"),
  google("gemini-4-hydrogen"),
  google("gemini-4-neon"),
  unknown("Google", "gemini-3-flash"),
  unknown("Google", "gemini-3.1-pro"),
  recorded("Kimi", "kimi-k2.7-code", 262_144, "https://platform.kimi.ai/docs/pricing/chat"),
  recorded("Kimi", "kimi-k3", 1_048_576, "https://platform.kimi.ai/docs/pricing/chat"),
  recorded("Meta", "muse-ember-1.1", 300_000, "https://docs.grok.com/build/agents-window/models/muse-ember-1-1"),
  recorded("Meta", "muse-spark-1.3", 300_000, "https://docs.grok.com/build/agents-window/models/muse-spark-1-3"),
  recorded("Meta", "muse-wonder-1.0", 300_000, "https://docs.grok.com/build/agents-window/models/muse-wonder"),
  openai("gpt-5.1", 400_000),
  openai("gpt-5.2", 400_000),
  openai("gpt-5.3-codex", 400_000),
  openai("gpt-5.4", 1_050_000),
  openai("gpt-5.4-mini", 400_000),
  openai("gpt-5.4-nano", 400_000),
  openai("gpt-5.5", 1_050_000),
  openai("gpt-5.6-luna", 1_050_000),
  openai("gpt-5.6-sol", 1_050_000),
  openai("gpt-5.6-terra", 1_050_000),
  openai("gpt-6-astra", 1_050_000),
  openai("gpt-6-luna", 1_050_000),
  openai("gpt-6-sol", 1_050_000),
  openai("gpt-6.1-sol", 1_050_000),
  openai("gpt-6.1-terra", 1_050_000),
  openai("gpt-6.2-astra", 1_050_000),
  openai("gpt-6.2-sol", 1_050_000),
  openai("gpt-6.3-astra", 1_050_000),
  recorded("SpaceXSI", "composer-2.5", 200_000, "https://docs.grok.com/build/agents-window/models/cursor-composer-2-5"),
  recorded("SpaceXSI", "grok-4.7", 500_000, "https://docs.grok.com/developers/models/grok-4.7"),
  unknown("SpaceXSI", "auto", "https://docs.grok.com/build/agents-window/help/models-and-usage/available-models"),
  unknown("SpaceXSI", "cursor-grok-4.5"),
  unknown("SpaceXSI", "cursor-grok-4.6"),
  recorded("Z.ai", "glm-5.2", 1_000_000, "https://docs.z.ai/guides/llm/glm-5.2"),
  unknown("Z.ai", "glm-5p3"),
  unknown("Z.ai", "glm-5p3-flash"),
];

const rowFor = (model: string): ModelWindowRow | undefined => {
  let best: ModelWindowRow | undefined;
  for (const row of MODEL_WINDOWS) {
    const matches = model === row.model || model.startsWith(`${row.model}-`) || model.startsWith(`${row.model}[`);
    if (matches && (best === undefined || row.model.length > best.model.length)) best = row;
  }
  return best;
};

/** The recorded window for a model id, or unknown when the table has none or marks it unknown. */
export const modelWindowOf = (model: string): RecordedWindow | "unknown" => {
  const row = rowFor(model.trim());
  if (row?.tokens === undefined || row.tokens === null || row.source === null) return "unknown";
  return { provider: row.provider, model: row.model, tokens: row.tokens, source: row.source };
};

const PLACEHOLDER_MODEL = "default";

/** Whether the table records a model's window, knows the model without its window, or misses it. */
const statusOf = (row: ModelWindowRow | undefined): HostModelWindow["status"] => {
  if (row === undefined) return "missing";
  return row.tokens === null ? "unknown" : "recorded";
};

/**
 * Every model an `ns hosts` listing names. A host whose only model line is `default` listed
 * none: that word is the listing's placeholder, not a model. A model with no row is missing.
 */
export const checkModelWindows = (hostsText: string): readonly HostModelWindow[] => {
  const checks: HostModelWindow[] = [];
  let host = "";
  let models: string[] = [];
  const flush = (): void => {
    const named = models.map((model) => model.replace(/ default$/, "").trim()).filter((model) => model !== "");
    const listed = named.length === 1 && named[0] === PLACEHOLDER_MODEL ? [] : named;
    for (const model of listed) {
      checks.push({ host, model, status: statusOf(rowFor(model)) });
    }
  };
  for (const line of hostsText.split(/\r?\n/)) {
    if (line.startsWith("host ")) {
      flush();
      host = line.slice("host ".length).trim();
      models = [];
    } else if (line.startsWith("model ")) {
      models.push(line.slice("model ".length));
    }
  }
  flush();
  return checks;
};
