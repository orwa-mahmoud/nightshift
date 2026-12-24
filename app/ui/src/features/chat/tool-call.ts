import type { ToolCall } from "./chat-thread";

/** What a tool call is, by how it is best shown. */
export type ToolKind = "edit" | "command" | "search" | "read" | "other";

const text = (value: unknown): string | null => (typeof value === "string" && value !== "" ? value : null);

const field = (input: unknown, ...names: readonly string[]): string | null => {
  if (typeof input !== "object" || input === null) return null;
  const record = input as Readonly<Record<string, unknown>>;
  for (const name of names) {
    const found = text(record[name]);
    if (found !== null) return found;
  }
  return null;
};

const EDIT_NAMES = /^(edit|write|multiedit|notebookedit|apply_patch|file change|edit_file|write_file|str_replace)/i;
const COMMAND_NAMES = /^(bash|shell|powershell|command|run_command|terminal)/i;
const SEARCH_NAMES = /^(grep|glob|search|websearch|web search|codebase_search|file_search|grep_search|list_dir|ls)/i;
const READ_NAMES = /^(read|read_file|notebookread|webfetch|fetch)/i;

/** What a tool server's tool is called by an agent: this, the server, the separator again and the tool. */
const MCP_PREFIX = "mcp__";
const MCP_SEPARATOR = "__";

/** What an agent calls a tool server's tool when it does not say which one it is. */
const UNNAMED = /^mcp: tool$/i;

/** What the app itself calls the tools of an agent that gives them no name. */
export const OWN_TOOL_NAMES = { command: "command", "file change": "fileChange" } as const;

/** A tool's name as a person reads it: one that a tool server offers names the server, then the tool; null when the agent names none. */
export const toolName = (name: string): string | null => {
  if (UNNAMED.test(name)) return null;
  if (!name.startsWith(MCP_PREFIX)) return name;
  const [server = "", ...tool] = name.slice(MCP_PREFIX.length).split(MCP_SEPARATOR);
  const named = tool.join(MCP_SEPARATOR);
  return server === "" || named === "" ? name : `${server}: ${named}`;
};

/** A tool call's kind, from its name and, where the name says little, the shape of its input. */
export const toolKind = (call: Pick<ToolCall, "name" | "input">): ToolKind => {
  if (EDIT_NAMES.test(call.name) || field(call.input, "old_string", "new_string") !== null) return "edit";
  if (COMMAND_NAMES.test(call.name) || field(call.input, "command") !== null) return "command";
  if (SEARCH_NAMES.test(call.name) || field(call.input, "pattern", "query") !== null) return "search";
  if (READ_NAMES.test(call.name)) return "read";
  return "other";
};

/** One line that says what a call is about: its command, its file, or what it searched for. */
export const toolSummary = (call: Pick<ToolCall, "name" | "input">): string => {
  const searched = toolKind(call) === "search" ? queryOf(call.input) : null;
  const said = searched ?? (changesOf(call.input).map((change) => change.path).join(", ") || null) ?? field(call.input, "command", "file_path", "path", "pattern", "query", "url", "description", "key", "name");
  return (said ?? "").trimStart().split("\n")[0] ?? "";
};

/** What a search looks for. */
const SEARCHED_FIELDS = ["pattern", "query"] as const;
const queryOf = (input: unknown): string | null => field(input, ...SEARCHED_FIELDS);

/** What a search was given besides what it looks for, such as the folder it looks in. */
export const searchedIn = (input: unknown): Readonly<Record<string, unknown>> =>
  queryOf(input) === null ? {} : Object.fromEntries(Object.entries(input as object).filter(([name]) => !SEARCHED_FIELDS.some((each) => each === name)));

/** The whole command a call runs, every line of it; empty for a call that runs none. */
export const commandOf = (input: unknown): string => field(input, "command") ?? "";

/** The file an edit changes, the text it takes out and the text it puts in. */
export const editOf = (input: unknown): { readonly file: string; readonly before: string; readonly after: string } => ({
  file: field(input, "file_path", "path", "notebook_path") ?? "",
  before: field(input, "old_string") ?? "",
  after: field(input, "new_string", "content", "new_source") ?? "",
});

export interface DiffLine {
  readonly sign: "+" | "-" | " ";
  readonly text: string;
}

interface FileChange {
  readonly path: string;
  /** Whether the file is added, deleted or updated. */
  readonly kind: string;
  /** The whole text of a file added or deleted; for one updated, the lines that change, each behind its sign. */
  readonly diff: string;
}

/** The files one call changes, as an agent that sends its edits as a list of changes gives them. */
const changesOf = (input: unknown): readonly FileChange[] => {
  const changes = typeof input === "object" && input !== null && "changes" in input ? input.changes : null;
  if (!Array.isArray(changes)) return [];
  return changes.flatMap((change: unknown) => {
    const path = field(change, "path");
    if (path === null) return [];
    const kind = typeof change === "object" && change !== null && "kind" in change ? field(change.kind, "type") : null;
    return [{ path, kind: kind ?? "update", diff: field(change, "diff") ?? "" }];
  });
};

const linesOfChange = ({ kind, diff }: FileChange): readonly DiffLine[] => {
  const whole = diff.replace(/\n$/, "");
  if (kind === "add") return diffLines("", whole);
  if (kind === "delete") return diffLines(whole, "");
  return (whole === "" ? [] : whole.split("\n")).map((line): DiffLine => {
    const sign = (["+", "-"] as const).find((each) => line.startsWith(each)) ?? " ";
    return { sign, text: sign === " " && !line.startsWith(" ") ? line : line.slice(1) };
  });
};

/** One file an edit changes, with the lines it takes out and puts in. */
export interface FileEdit {
  readonly file: string;
  readonly lines: readonly DiffLine[];
}

/** What an edit changes, file by file; none when it says neither a file nor a line. */
export const editsOf = (input: unknown): readonly FileEdit[] => {
  const changes = changesOf(input);
  if (changes.length > 0) return changes.map((change) => ({ file: change.path, lines: linesOfChange(change) }));
  const { file, before, after } = editOf(input);
  const lines = diffLines(before, after);
  return file === "" && lines.length === 0 ? [] : [{ file, lines }];
};

/** The lines an edit takes out and puts in, with the lines both share at either end kept as context. */
export const diffLines = (before: string, after: string): DiffLine[] => {
  const was = before === "" ? [] : before.split("\n");
  const now = after === "" ? [] : after.split("\n");
  let head = 0;
  while (head < was.length && head < now.length && was[head] === now[head]) head += 1;
  let tail = 0;
  while (tail < was.length - head && tail < now.length - head && was[was.length - 1 - tail] === now[now.length - 1 - tail]) tail += 1;
  return [
    ...was.slice(0, head).map((line): DiffLine => ({ sign: " ", text: line })),
    ...was.slice(head, was.length - tail).map((line): DiffLine => ({ sign: "-", text: line })),
    ...now.slice(head, now.length - tail).map((line): DiffLine => ({ sign: "+", text: line })),
    ...was.slice(was.length - tail).map((line): DiffLine => ({ sign: " ", text: line })),
  ];
};

/** The files a search found: the path each line of its result opens with. None when a line says anything else, so nothing it found is left out. */
export const filesFound = (result: string): string[] => {
  const seen = new Set<string>();
  for (const line of result.split("\n").filter((each) => each.trim() !== "")) {
    const path = /^([\w@.~/\\-][^\s:]*\.[A-Za-z0-9]+)(?::\d+)?(?::|$)/.exec(line.trim())?.[1];
    if (path === undefined) return [];
    seen.add(path);
  }
  return [...seen];
};
