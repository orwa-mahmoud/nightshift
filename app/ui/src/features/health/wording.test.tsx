import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import type { HealthFinding, ProjectHealth } from "@contracts/health";
import { HEALTH_AREAS, HEALTH_LEVELS, HEALTH_STATES, REPAIR_OUTCOMES } from "@contracts/health";
import { NAMESPACES } from "@core/constants";
import { formatDateTime } from "@core/format";
import { i18n } from "@core/i18n";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { MemoryRouter } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { HealthPanel } from "./HealthPanel";

const REPOSITORY = join(import.meta.dirname, "../../../../..");
const CORE = join(REPOSITORY, "core/crates");
const HOSTS = join(REPOSITORY, "plugins/nightshift/hosts");
const LEFT_TO_RIGHT = "\u2066";
const END_ISOLATE = "\u2069";
const englishOf = (file: string): unknown => JSON.parse(readFileSync(join(import.meta.dirname, "../../locales/en", file), "utf8"));
const { doctor, retention } = englishOf("health.json") as { doctor: Record<string, unknown>; retention: Record<string, unknown> };
/** The reasons against a records folder, which the Projects page words. */
const { refused } = (englishOf("projects.json") as { records: { refused: Record<string, unknown> } }).records;
/** Why the core did not do something, worded for every screen. */
const { reason } = englishOf("common.json") as { reason: Record<string, unknown> };

const rustFiles = (folder: string): string[] =>
  readdirSync(folder, { withFileTypes: true }).flatMap((entry) => {
    const path = join(folder, entry.name);
    if (entry.isDirectory()) return rustFiles(path);
    return entry.name.endsWith(".rs") ? [path] : [];
  });

/** Every key the core words a sentence by: each `said!`, why a watchman did not arm, and the families it keys by a host, a code or a state. */
const coreKeys = (): readonly string[] => {
  const keys = new Set<string>();
  // The macro's own file shows how to call it, with a key of its example.
  for (const file of ["nightshift-infra/src", "nightshift-application/src"].flatMap((folder) => rustFiles(join(CORE, folder))).filter((path) => !path.endsWith("said.rs"))) {
    for (const [, key] of readFileSync(file, "utf8").matchAll(/said!\(\s*"(\w+)"/g)) if (key !== undefined) keys.add(key);
  }
  for (const [, key] of readFileSync(join(CORE, "nightshift-application/src/verbs/start_watchman.rs"), "utf8").matchAll(/key: "(\w+)"/g)) if (key !== undefined) keys.add(key);
  for (const [, code] of readFileSync(join(CORE, "nightshift-domain/src/watch_reason.rs"), "utf8").matchAll(/\(\s*"([\w-]+)",\s*"/g)) keys.add(`watchReason.${code ?? ""}`);
  keys.add("watchReason.unknown");
  for (const state of ["fresh", "stale", "absent"]) keys.add(`liveness.${state}`);
  for (const mode of ["repository", "workspace", "artifact"]) keys.add(`workMode.${mode}`);
  for (const note of ["top", "runs", "beside"]) keys.add(`layoutNote.${note}`);
  for (const offer of ["migrateOffer", "entriesOffer", "contractsOffer"]) keys.add(offer);
  // A host's own sentences, keyed by the host, for each field its settings file fills.
  const fields = { HOOKS_TRUST: "hooksTrust", PLUGIN_INSTALL_STEPS: "installSteps", PLUGIN_UPDATE_STEPS: "updateSteps" } as const;
  for (const file of readdirSync(HOSTS).filter((name) => name.endsWith(".conf"))) {
    const text = readFileSync(join(HOSTS, file), "utf8");
    for (const [field, key] of Object.entries(fields)) if (new RegExp(`^NS_HOST_${field}='.+'`, "m").test(text)) keys.add(`${key}.${file.replace(/\.conf$/, "")}`);
  }
  return [...keys].toSorted();
};

const has = (path: string): boolean =>
  [doctor.found, doctor.advice, doctor.phrase, refused, retention.reason, reason].some((place) => {
    const value = path.split(".").reduce<unknown>((node, part) => (typeof node === "object" && node !== null ? (node as Record<string, unknown>)[part] : undefined), place);
    return typeof value === "string";
  });

const finding = (over: Partial<HealthFinding>): HealthFinding => ({ level: HEALTH_LEVELS.works, area: HEALTH_AREAS.shifts, text: "shift is armed", words: { key: "armed", values: {} }, action: null, advice: null, fix: null, choices: [], ...over });

const RECORD = finding({
  level: HEALTH_LEVELS.broken,
  area: HEALTH_AREAS.records,
  text: ".nightshift/shifts/night/contract.md cannot be read as text",
  words: { key: "recordNotText", values: { path: ".nightshift/shifts/night/contract.md" } },
  action: "keep its bytes and put it back from a surviving copy with ns repair record --file .nightshift/shifts/night/contract.md; nothing is put back when the copies disagree",
  advice: { key: "recordNotText", values: { command: "ns repair record --file .nightshift/shifts/night/contract.md" } },
  fix: ["repair", "record", "--file", ".nightshift/shifts/night/contract.md"],
});
const SCHEDULE = finding({
  level: HEALTH_LEVELS.attention,
  area: HEALTH_AREAS.project,
  text: "the crontab line `0 3 * * * ns start-run` calls `ns start-run`, which is now `ns start-shift`",
  words: {
    key: "scheduleStale",
    values: {
      schedule: { key: "keptCrontab", values: { line: "0 3 * * * ns start-run" } },
      wrong: { all: [{ key: "callsRenamed", values: { old: "start-run", now: "start-shift" } }], or: false },
    },
  },
});
const WORKS = finding({ text: "stall attempts 0", words: { key: "stallAttempts", values: { count: "0" } } });
const NEW_SENTENCE = finding({ level: HEALTH_LEVELS.attention, text: "a sentence this app has no wording for", words: { key: "fromALaterCore", values: {} } });
const NEW_VALUE = finding({ level: HEALTH_LEVELS.attention, text: "the deadline file names another value", words: { key: "deadlineDiffers", values: { file: "100" } } });

const health = (findings: readonly HealthFinding[]): ProjectHealth => ({ projectId: "p1", name: "harbor", state: HEALTH_STATES.read, reports: [{ shift: "night", findings }], detail: null });

const open = async (language: string, findings: readonly HealthFinding[]) => {
  await i18n.changeLanguage(language);
  stubFetch(({ url, method }) => {
    if (method === "POST") return Response.json({ done: false, outcome: REPAIR_OUTCOMES.refused, heldBy: null, said: "refuse record night/contract.md: no surviving copy", health: health(findings) });
    return url === "/api/projects/p1/health" ? Response.json(health(findings)) : new Response(null, { status: 404 });
  });
  renderWithProviders(
    <MemoryRouter>
      <HealthPanel projectId="p1" withArchiving={({ children }) => children({ can: () => false, ask: () => undefined, lineOf: () => null })} />
    </MemoryRouter>,
  );
  await screen.findAllByTestId("health-finding");
};

describe("Doctor's findings in the app's language", () => {
  afterEach(async () => {
    cleanup();
    vi.unstubAllGlobals();
    await i18n.changeLanguage("en");
  });

  it("has a wording for every sentence the core can send", () => {
    expect(coreKeys().filter((key) => !has(key))).toEqual([]);
  });

  it.each(["ar", "hi"])("shows each finding and its advice in %s, the paths and commands as written, and the fix's answer too", async (language) => {
    await open(language, [RECORD, SCHEDULE]);
    await i18n.loadNamespaces(NAMESPACES.health);
    const [record, schedule] = screen.getAllByTestId("health-finding");
    // The words as the language's file holds them, each placeholder filled.
    const wordsOf = (key: string, values: Record<string, string>): string => {
      const template: unknown = i18n.getResource(language, NAMESPACES.health, key);
      if (typeof template !== "string") throw new Error(`${language} has no ${key}`);
      return template.replaceAll(/\{\{(\w+)\}\}/g, (_, name: string) => values[name] ?? "");
    };
    const path = `${LEFT_TO_RIGHT}.nightshift/shifts/night/contract.md${END_ISOLATE}`;
    expect(record).toHaveTextContent(wordsOf("doctor.found.recordNotText", { path }));
    expect(record).not.toHaveTextContent("cannot be read as text");
    expect(record).not.toHaveTextContent("surviving copy");
    expect(record?.textContent).toContain(`${LEFT_TO_RIGHT}ns repair record --file .nightshift/shifts/night/contract.md${END_ISOLATE}`);
    // A sentence made of phrases is worded phrase by phrase.
    // Backticks mark code, which shows without them.
    expect(schedule).toHaveTextContent(wordsOf("doctor.phrase.callsRenamed", { old: `${LEFT_TO_RIGHT}start-run${END_ISOLATE}`, now: `${LEFT_TO_RIGHT}start-shift${END_ISOLATE}` }).replaceAll("`", ""));
    expect(schedule).not.toHaveTextContent("which is now");
    fireEvent.click(within(record ?? document.body).getByRole("button", { name: wordsOf("fix", {}) }));
    const answer = await screen.findByTestId("health-repair");
    expect(answer).toHaveTextContent(wordsOf("repaired.refused", {}));
    expect(answer).not.toHaveTextContent("would not run");
  });

  it("writes a moment as a day and time, and a number too large to be one as it is", async () => {
    const differs = (file: number) => finding({ level: HEALTH_LEVELS.attention, text: "the deadlines differ", words: { key: "deadlineDiffers", values: { file: { at: file }, policy: { at: 1_798_020_000 } } } });
    await open("en", [differs(1_798_106_400), differs(Number.MAX_SAFE_INTEGER)]);
    const [first, second] = screen.getAllByTestId("health-finding");
    expect(first).toHaveTextContent(formatDateTime("en", new Date(1_798_106_400_000)));
    expect(first).not.toHaveTextContent("1798106400");
    expect(second).toHaveTextContent(String(Number.MAX_SAFE_INTEGER));
  });

  it("shows Doctor's own sentence when the app has no wording for it, or its wording names a value Doctor did not send", async () => {
    await open("ar", [NEW_SENTENCE, NEW_VALUE, WORKS]);
    await waitFor(() => { expect(screen.getAllByTestId("health-finding")).toHaveLength(2); });
    const [first, second] = screen.getAllByTestId("health-finding");
    expect(first).toHaveTextContent("a sentence this app has no wording for");
    expect(second).toHaveTextContent("the deadline file names another value");
    expect(second?.textContent).not.toContain("{{");
  });
});
