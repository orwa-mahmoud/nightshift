import type { ReceiptDocument, ShiftDetail } from "@contracts/shifts";
import { HTTP_STATUS } from "@contracts/api";
import { CHECK_RESULTS, EVIDENCE_KINDS, FINDING_KINDS, ITEM_STATES, RECEIPT_KINDS, SHIFT_ERROR_CODES, SHIFT_STATES } from "@contracts/shifts";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import template from "../../../../../plugins/nightshift/skills/nightshift/references/templates/receipt-item.md?raw";
import { holdRequests, stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { emptyShift } from "../../../test/shift";
import { ReceiptView } from "./ReceiptView";

const BASE = "02-keep-the-heading-n2co";
const FOLDER = ".nightshift/shifts/export-notes/receipts";

const USAGE = [
  "<!-- usage -->",
  "| Tokens | Amount |",
  "| --- | ---: |",
  "| input | 800 |",
  "",
  "<!-- tokens 800 100 2000 300 40 -->",
  "<!-- session-data",
  "a11ce001 1794971400 1794973200 1500 500 200 usage%20limit cw=100 cr=2000 rea=40 paused=300 why=usage%20limit host=cursor/composer-2.5 shift=export-notes",
  "b22df002 1794973800 1794975300 1200 300 100 ticked host=claude/claude-opus-5 shift=export-notes",
  "-->",
  "<!-- /usage -->",
].join("\n");

/** What an item writes under each heading of the shipped template. */
const BODIES: Readonly<Record<string, string>> = {
  "What was delivered": "- The export keeps its heading.\n- A reader finds the column by name.",
  Why: "Renaming the column would break the one reader.",
  "Tried and rejected": "- A second column: two names for one thing.",
  Verification: [
    "- `npm run lint` — passed (4s)",
    "- `npm test` — failed, then passed on the second run (31s)",
    "  ```text",
    "  142 passed",
    "  ```",
    "- `npx tsc --noEmit` — passed",
    "- `npm run build` — not run, the build is unchanged",
    "- `npm run test:coverage` — unavailable — no coverage tool here",
  ].join("\n"),
  "Database changes": `![Database changes](./${BASE}/database.svg)\n\n- ＋ index on notes.title\n\n⚠ The legacy column is dropped with its data.`,
  "Not verified": "- The Windows path, no runner on this computer.",
  Evidence: [
    `![Login before](./${BASE}/login-before.png)`,
    `![Login after](./${BASE}/login-after.png)`,
    `![The export](./${BASE}/export.png)`,
    "",
    `- The recording: [the shift](./${BASE}/run.mp4)`,
    `- The file the export wrote: [sample-columns.txt](./${BASE}/sample-columns.txt)`,
    `- The trace: [trace.json](./${BASE}/trace.json)`,
    "- Lighthouse: unavailable — no browser on this computer",
    "",
    "| Measure | Before | After |",
    "| --- | ---: | ---: |",
    "| Export time (ms) | 200 | 150 |",
    "| Memory (MB) | 40 | 44 |",
    "| Requests | 1,250 | 1,000 |",
    "| Start | 1.2 s | 800 ms |",
  ].join("\n"),
  "Check it yourself": "- Run `ns pages`.\n- Open the export.\n- Read the first line.",
  Outputs: "- `1a2b3c4d5e6f7a8b` feat: keep the column heading\n- [the export module](./src/export.ts)",
  "Parked decisions and snags": "- Decision: keep the column name. Default: keep it.\n- Snag: a blank line was counted as an entry.",
};

const templateHeadings = [...template.matchAll(/^## (.+)$/gm)].map((match) => match[1] ?? "");

/** A receipt that fills every section the shipped template names, in the template's own order. */
const shippedReceipt = (extra = ""): string =>
  [`# 2. Keep the column heading.`, USAGE, "The heading stays Title. A helper on Cursor wrote the change.", ...templateHeadings.map((heading) => `## ${heading}\n\n${BODIES[heading] ?? ""}`), extra].join("\n\n");

const receiptOf = (markdown: string): ReceiptDocument => ({ id: BASE, itemId: "n2co", path: `${FOLDER}/${BASE}.md`, kind: RECEIPT_KINDS.receipt, markdown });

const SHIFT: ShiftDetail = emptyShift("export-notes", {
  items: [
    { number: 1, id: "w1ex", title: "Write the folder export.", state: ITEM_STATES.ticked, closing: null, ownerMarked: false, receiptId: "01-write-the-folder-export-w1ex", criteria: [], builder: null },
    { number: 2, id: "n2co", title: "Keep the column heading.", state: ITEM_STATES.ticked, closing: null, ownerMarked: false, receiptId: BASE, criteria: [], builder: null },
  ],
  receipts: [
    { id: "01-write-the-folder-export-w1ex", itemId: "w1ex", path: `${FOLDER}/01-write-the-folder-export-w1ex.md`, kind: RECEIPT_KINDS.receipt },
    { id: BASE, itemId: "n2co", path: `${FOLDER}/${BASE}.md`, kind: RECEIPT_KINDS.receipt },
  ],
  evidence: [
    { id: "a", path: `${FOLDER}/${BASE}/sample-columns.txt`, kind: EVIDENCE_KINDS.file },
    { id: "b", path: `${FOLDER}/${BASE}/run.mp4`, kind: EVIDENCE_KINDS.file },
  ],
  checks: [
    { command: "npm run lint", itemId: "n2co", result: CHECK_RESULTS.passed, attempts: [{ at: 1794975000, result: CHECK_RESULTS.passed, exit: 0, reason: "item gate" }] },
    {
      command: "npm test",
      itemId: "n2co",
      result: CHECK_RESULTS.passed,
      attempts: [
        { at: 1794975100, result: CHECK_RESULTS.failed, exit: 1, reason: "item gate" },
        { at: 1794975200, result: CHECK_RESULTS.passed, exit: 0, reason: "item gate, second run" },
      ],
    },
    { command: "npm run build", itemId: "n2co", result: CHECK_RESULTS.notVerified, attempts: [] },
    { command: "npm run lint", itemId: "w1ex", result: CHECK_RESULTS.failed, attempts: [{ at: 1794970000, result: CHECK_RESULTS.failed, exit: 2, reason: "item gate" }] },
  ],
  review: { findings: [{ kind: FINDING_KINDS.unverified, itemId: "n2co", receiptId: BASE, decisionId: null, title: "Keep the column heading.", note: "The Windows path, no runner on this computer." }], first: [BASE], recordedOrder: false },
});

/** Shows the receipt and waits for its words to load. */
const show = async (markdown: string, shift: ShiftDetail | null = SHIFT) => {
  renderWithProviders(<ReceiptView projectId="p1" shiftId="export-notes" receipt={receiptOf(markdown)} shift={shift} />);
  await screen.findByTestId("receipt-view");
};

const partsOf = (): string[] => [...screen.getByTestId("receipt-view").querySelectorAll(":scope > [data-part]")].map((part) => part.getAttribute("data-part") ?? "");

describe("a receipt laid out by its parts", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("draws every part of a shipped-template receipt in its place", async () => {
    stubFetch(() => new Response(null, { status: 404 }));
    await show(shippedReceipt());
    expect(templateHeadings).toHaveLength(Object.keys(BODIES).length);
    expect(partsOf()).toEqual(["header", "summary", "delivered", "approach", "rejected", "checks", "gates", "database", "notVerified", "evidence", "steps", "outputs", "parked", "sessions"]);
    const view = screen.getByTestId("receipt-view");
    const part = (name: string) => within(view.querySelector<HTMLElement>(`:scope > [data-part="${name}"]`) ?? view);

    const header = part("header");
    expect(header.getByText("Item 2")).toBeInTheDocument();
    expect(header.getByTestId("receipt-state")).toHaveTextContent("Done");
    expect(part("sessions").getByTestId("receipt-tokens")).toHaveAccessibleName(/Input 800.*Cache read 2,000.*Output 300/);
    expect(header.getByText(/Cursor · Composer 2\.5, Claude Code · Opus 5/)).toBeInTheDocument();

    const stated = part("checks").getAllByTestId("stated-check");
    expect(stated).toHaveLength(5);
    const categoryOf = (command: string) => stated.find((check) => check.textContent.includes(command))?.closest("[data-category]")?.getAttribute("data-category");
    expect([categoryOf("npm run lint"), categoryOf("npx tsc"), categoryOf("npm test"), categoryOf("npm run build"), categoryOf("test:coverage")]).toEqual(["formatLint", "types", "tests", "build", "coverage"]);
    const result = (command: string) => stated.find((check) => check.textContent.includes(command))?.querySelector("[data-result]")?.getAttribute("data-result");
    expect([result("npm run lint"), result("npm test"), result("npm run build"), result("test:coverage")]).toEqual([CHECK_RESULTS.passed, CHECK_RESULTS.failed, CHECK_RESULTS.notVerified, CHECK_RESULTS.unavailable]);

    expect(part("database").getByTestId("evidence-image")).toHaveTextContent(`${BASE}/database.svg`);
    expect(view.querySelector('[data-part="notVerified"]')).toHaveAttribute("role", "note");
    expect(part("notVerified").getByText("The Windows path, no runner on this computer.")).toBeInTheDocument();

    const evidence = part("evidence");
    const pair = within(evidence.getByTestId("evidence-pair")).getAllByTestId("evidence-image");
    expect(pair.map((image) => [image.textContent, image.querySelector("img")?.getAttribute("src")])).toEqual([["Before", expect.stringContaining("login-before.png")], ["After", expect.stringContaining("login-after.png")]]);
    expect(within(evidence.getByTestId("evidence-gallery")).getAllByTestId("evidence-image")).toHaveLength(1);
    const files = evidence.getAllByTestId("evidence-file");
    expect(files.map((file) => [file.textContent.includes("trace.json"), file.getAttribute("data-present")])).toEqual([[false, "true"], [false, "true"], [true, "false"]]);
    expect(files[2]).toHaveTextContent("Missing");
    expect(evidence.getByTestId("evidence-unavailable")).toHaveTextContent("Lighthouse: unavailable — no browser on this computer");
    expect(evidence.getAllByTestId("measure-change").map((cell) => cell.textContent)).toEqual(["-25%", "+10%", "-20%", "—"]);

    await userEvent.click(evidence.getByRole("button", { name: "Open The export" }));
    const viewer = await screen.findByTestId("evidence-viewer");
    expect(within(viewer).getByTestId("evidence-viewer-item")).toHaveTextContent("2. Keep the column heading.");
    expect(within(viewer).getByTestId("evidence-place")).toHaveTextContent("2 of 3");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => { expect(screen.queryByTestId("evidence-viewer")).toBeNull(); });

    expect(within(part("steps").getByTestId("receipt-steps")).getAllByRole("listitem")).toHaveLength(3);
    expect([...part("outputs").getByTestId("receipt-outputs").querySelectorAll("[data-output]")].map((line) => line.getAttribute("data-output"))).toEqual(["commit", "file"]);
    expect(part("parked").getAllByTestId("receipt-card")).toHaveLength(2);
    expect(part("sessions").getAllByTestId("receipt-session")).toHaveLength(2);
  });

  it("shows, beside the receipt, what verification says of the actions on its item, and nothing when none name it", async () => {
    const action = (actionId: string, targets: readonly string[], verification: string) => ({
      payload: { v: 1, action: "item.approve", actionId, workspace: "w", targets, revision: "r", outcome: "approved", at: "2026-11-18T08:00:00Z", actor: "ana", role: "approved", character: null, delegation: null, agent: null, keyId: "k1" },
      computer: "",
      verification,
      reason: "",
      uncertainTiming: false,
      introduced: null,
      conflicts: [],
    });
    stubFetch(({ url }) =>
      url.endsWith("/attestation")
        ? Response.json({ actions: [action("a1", ["n2co"], "verified"), action("a2", ["n2co"], "disputed"), action("a3", ["w1ex"], "invalid")], missingHistory: [], incomplete: true })
        : new Response(null, { status: 404 }),
    );
    await show(shippedReceipt());
    const signatures = await screen.findByTestId("record-signatures");
    expect([...signatures.querySelectorAll("[data-verification]")].map((badge) => badge.getAttribute("data-verification"))).toEqual(["verified", "disputed"]);
  });

  it("names the item its work is counted with, beside the time it does have", async () => {
    stubFetch(() => new Response(null, { status: 404 }));
    const line = "c33ef003 1794975300 1794975300 - - - ticked cw=- cr=- rea=- paused=- host=claude/claude-opus-5 shift=export-notes counted=1.%20Write%20the%20export.";
    await show(shippedReceipt().replace("\n-->\n<!-- /usage -->", `\n${line}\n-->\n<!-- /usage -->`));
    const header = within(screen.getByTestId("receipt-view").querySelector<HTMLElement>('[data-part="header"]') ?? document.body);
    expect(header.getByText("counted with “1. Write the export.”")).toBeInTheDocument();
    expect(header.getByText(/45 min working/)).toBeInTheDocument();
  });

  it("reads a paragraph wrapped in the file as one flowing paragraph", async () => {
    stubFetch(() => new Response(null, { status: 404 }));
    await show("# 2. Keep the heading.\n\n## Why\n\nRenaming the column would break\nthe one reader that names it.\n");
    // The line break in the file shows as a space: the paragraph is not drawn with its source breaks kept.
    expect(screen.getByText(/Renaming the column would break/)).toHaveStyle({ whiteSpace: "normal" });
  });

  it("opens a record the receipt links to outside its folder, and leaves a link out of the project as text", async () => {
    stubFetch(() => new Response(null, { status: 404 }));
    await show("# 2. Keep the heading.\n\n## Parked decisions and snags\n\n- [Keep the name](../inbox/decisions/keep-the-name-k7qm.md)\n- [Away](../../../../../../secrets.md)\n");
    expect(screen.getByRole("link", { name: "Keep the name" })).toHaveAttribute("href", "/api/projects/p1/record-files/.nightshift/shifts/export-notes/inbox/decisions/keep-the-name-k7qm.md");
    expect(screen.queryByRole("link", { name: "Away" })).toBeNull();
  });

  it("shows no database part for a receipt without that section, and an owner's section as readable text", async () => {
    stubFetch(() => new Response(null, { status: 404 }));
    const withoutDatabase = shippedReceipt("## Rollout notes\n\nShip it behind the flag.\n\n| Step | Owner |\n| --- | --- |\n| Flip the flag | Mina |").replace(/## Database changes[\s\S]*?(?=## Not verified)/, "");
    await show(withoutDatabase);
    expect(partsOf()).not.toContain("database");
    const owner = screen.getByRole("region", { name: "Rollout notes" });
    expect(owner).toHaveAttribute("data-part", "text");
    expect(within(owner).getByText("Ship it behind the flag.")).toBeInTheDocument();
    expect(within(owner).getByRole("cell", { name: "Flip the flag" })).toBeInTheDocument();
  });

  it("never shows the receipt as Markdown: no heading marks, table rules or tool comments reach the page", async () => {
    stubFetch(() => new Response(null, { status: 404 }));
    await show(shippedReceipt());
    const text = screen.getByTestId("receipt-view").textContent;
    for (const mark of ["## ", "| ---", "<!--", "session-data", "](./", "**"]) expect(text, mark).not.toContain(mark);
    // The only block of code is the output the receipt itself fenced under a check.
    expect([...screen.getByTestId("receipt-view").querySelectorAll("pre")].map((block) => block.textContent)).toEqual(["142 passed"]);
  });

  it("names the sections that say none in one line, and keeps where the time went out of the last section", async () => {
    stubFetch(() => new Response(null, { status: 404 }));
    const table = "<!-- nightshift:time-states -->\n| Where the time went | |\n| --- | --- |\n| working | 41s |\n<!-- /nightshift:time-states -->";
    await show(`# 2. Keep the column heading.\n\n${USAGE}\n\n## What was delivered\n\nThe heading.\n\n## Tried and rejected\n\n- None.\n\n## Outputs\n\nNone.\n\n${table}`);
    expect(partsOf()).toEqual(["header", "gates", "delivered", "sessions"]);
    expect(screen.getByTestId("receipt-none")).toHaveTextContent("Tried and rejected · Outputs");
    expect(within(screen.getByLabelText("Time and tokens")).getByRole("cell", { name: "41s" })).toBeInTheDocument();
  });

  it("shows each gate's recorded result with every attempt in order, and never reads a check that did not run as passed", async () => {
    stubFetch(() => new Response(null, { status: 404 }));
    await show(shippedReceipt());
    const gates = within(screen.getByTestId("gate-checks")).getAllByTestId("gate-check");
    const read = (gate: HTMLElement) => ({
      command: gate.querySelector("code")?.textContent,
      result: gate.querySelector(":scope > div [data-result]")?.getAttribute("data-result"),
      attempts: [...gate.querySelectorAll('[data-testid="check-attempts"] [data-result]')].map((attempt) => attempt.getAttribute("data-result")),
    });
    expect(gates.map(read)).toEqual([
      { command: "npm run lint", result: CHECK_RESULTS.passed, attempts: [CHECK_RESULTS.passed] },
      { command: "npm test", result: CHECK_RESULTS.passed, attempts: [CHECK_RESULTS.failed, CHECK_RESULTS.passed] },
      { command: "npm run build", result: CHECK_RESULTS.notVerified, attempts: [] },
    ]);
    expect(within(gates[2] ?? document.body).getByText("No attempt is recorded for this check.")).toBeInTheDocument();
    expect(within(gates[1] ?? document.body).getByText(/item gate, second run/)).toBeInTheDocument();
  });
});

describe("what ran, under a receipt", () => {
  afterEach(() => vi.unstubAllGlobals());

  /** A receipt that links the page of what ran. */
  const linking = () => `${shippedReceipt()}\n<!-- commands -->\n**What ran:** [commands.md](./${BASE}/commands.md)\n<!-- /commands -->\n`;
  const openCommands = () => { fireEvent.click(screen.getByRole("button", { name: "Show what ran" })); };
  const attempt = (at: number, outcome: "passed" | "failed", failedTests: readonly string[] | null, result: string) => ({ at, outcome, exit: outcome === "failed" ? 101 : null, result, call: `call-${String(at)}`, failedTests, bytes: 1 });
  const COMMANDS = {
    groups: [
      {
        shown: "cargo test",
        scope: "core",
        attempts: [
          attempt(1794971400, "failed", ["a::one", "a::two"], "test result: FAILED. 1 passed; 2 failed"),
          attempt(1794971500, "failed", ["a::two", "c::new"], "test result: FAILED. 1 passed; 2 failed"),
          attempt(1794971600, "passed", [], "test result: ok. 3 passed; 0 failed"),
        ],
      },
      { shown: "npm run lint", scope: "", attempts: [{ ...attempt(1794971700, "failed", null, "2 problems"), call: "" }] },
    ],
    discrepancies: [{ shown: "npm run lint", claim: "`npm run lint` — passed (4s)", observed: "failed" }],
  };
  const LONG = "x".repeat(25000);
  /** Answers the receipt's requests and returns every address asked for. */
  const answer = (outputs: Readonly<Record<string, string | null>>): string[] => {
    const asked: string[] = [];
    stubFetch(({ url }) => {
      asked.push(url);
      if (url.endsWith("/commands")) return Response.json(COMMANDS);
      const call = /commands\/([^/]+)\/output\?offset=(\d+)&limit=(\d+)/.exec(url);
      if (call === null) return new Response(null, { status: 404 });
      const whole = outputs[call[1] ?? ""] ?? null;
      if (whole === null) return Response.json({ available: false, text: "", offset: 0, total: 0, cutByHost: false });
      // The core counts an emoji as one character, a string as two.
      const characters = Array.from(whole);
      const offset = Number(call[2]);
      return Response.json({ available: true, text: characters.slice(offset, offset + Number(call[3])).join(""), offset, total: characters.length, cutByHost: false });
    });
    return asked;
  };

  it("says nothing of what ran where the receipt does not link it, and asks for the list only on a click", async () => {
    const asked = answer({});
    await show(shippedReceipt());
    expect(document.querySelector('[data-part="ran"]')).toBeNull();
    cleanup();
    await show(linking());
    expect(asked.some((url) => url.endsWith("/commands"))).toBe(false);
    openCommands();
    expect(await screen.findByTestId("what-ran")).toBeInTheDocument();
  });

  it("shows each command once with how it stands, and its attempts only when asked", async () => {
    answer({});
    await show(linking());
    openCommands();
    const ran = within(await screen.findByTestId("what-ran"));
    const groups = ran.getAllByTestId("command-group");
    expect(groups.map((group) => group.getAttribute("data-outcome"))).toEqual(["passed", "failed"]);
    const suite = within(groups[0] ?? document.body);
    expect(suite.getByText("Passed after 2 failed attempts.")).toBeInTheDocument();
    expect(suite.getAllByTestId("command-attempt")).toHaveLength(1);
    fireEvent.click(suite.getByRole("button", { name: "3 attempts" }));
    const attempts = suite.getAllByTestId("command-attempt");
    expect(attempts.map((row) => row.getAttribute("data-outcome"))).toEqual(["failed", "failed", "passed"]);
    // The same two failures by count, but not the same tests.
    expect(attempts[1]).toHaveTextContent("Newly failing: c::new");
    expect(attempts[1]).toHaveTextContent("No longer failing: a::one");
    expect(attempts[1]).toHaveTextContent("Still failing: a::two");
    expect(ran.getByTestId("command-discrepancy")).toHaveTextContent("npm run lint last ended as Failed");
    // A command the host gave no id for has no output to ask for.
    expect(within(groups[1] ?? document.body).queryByRole("button", { name: "Show output" })).toBeNull();
  });

  it("reads a command's output a portion at a time, only once asked", async () => {
    const asked = answer({ "call-1794971600": LONG });
    await show(linking());
    openCommands();
    const suite = within((await screen.findAllByTestId("command-group"))[0] ?? document.body);
    expect(asked.some((url) => url.includes("/output"))).toBe(false);
    fireEvent.click(suite.getByRole("button", { name: "Show output" }));
    const output = await suite.findByTestId("command-output");
    expect(output.textContent).toHaveLength(20000);
    expect(suite.getByText("20,000 of 25,000 characters")).toBeInTheDocument();
    fireEvent.click(suite.getByRole("button", { name: "Show more" }));
    await waitFor(() => { expect(suite.getByTestId("command-output").textContent).toHaveLength(25000); });
    expect(suite.queryByRole("button", { name: "Show more" })).toBeNull();
  });

  it("leaves nothing out between two portions of an output with emoji", async () => {
    const whole = `${"🚀".repeat(20)}${LONG}the end`;
    answer({ "call-1794971600": whole });
    await show(linking());
    openCommands();
    const suite = within((await screen.findAllByTestId("command-group"))[0] ?? document.body);
    fireEvent.click(suite.getByRole("button", { name: "Show output" }));
    expect(await suite.findByText("20,000 of 25,027 characters")).toBeInTheDocument();
    fireEvent.click(suite.getByRole("button", { name: "Show more" }));
    await waitFor(() => { expect(suite.getByTestId("command-output").textContent).toBe(whole); });
  });

  it("says so when the session that holds the output is gone", async () => {
    answer({});
    await show(linking());
    openCommands();
    const suite = within((await screen.findAllByTestId("command-group"))[0] ?? document.body);
    fireEvent.click(suite.getByRole("button", { name: "Show output" }));
    expect(await suite.findByTestId("command-output-unavailable")).toHaveTextContent("The output is not available");
  });

  it("does not say the output is gone when it could not be read, and reads it again", async () => {
    let reachable = false;
    stubFetch(({ url }) => {
      if (url.endsWith("/commands")) return Response.json(COMMANDS);
      if (!url.includes("/output")) return new Response(null, { status: 404 });
      return reachable ? Response.json({ available: true, text: "2 passed", offset: 0, total: 8, cutByHost: false }) : new Response(null, { status: 500 });
    });
    await show(linking());
    openCommands();
    const suite = within((await screen.findAllByTestId("command-group"))[0] ?? document.body);
    fireEvent.click(suite.getByRole("button", { name: "Show output" }));
    expect(await suite.findByRole("alert")).toBeInTheDocument();
    expect(suite.queryByTestId("command-output-unavailable")).toBeNull();
    reachable = true;
    fireEvent.click(suite.getByRole("button", { name: "Try again" }));
    expect(await suite.findByTestId("command-output")).toHaveTextContent("2 passed");
  });

  it("keeps the receipt's own words where no record of the commands is at hand", async () => {
    stubFetch(() => new Response(null, { status: 404 }));
    await show(`${shippedReceipt()}\n<!-- commands -->\n## What ran\n\n| Command | Stands |\n| --- | --- |\n| \`cargo test\` | passed after 2 failed attempts |\n<!-- /commands -->\n`);
    expect(screen.queryByText("passed after 2 failed attempts")).toBeNull();
    openCommands();
    const view = screen.getByTestId("receipt-view");
    const part = within(view.querySelector<HTMLElement>(':scope > [data-part="ran"]') ?? view);
    expect(await part.findByText("passed after 2 failed attempts")).toBeInTheDocument();
    expect(screen.queryByTestId("what-ran")).toBeNull();
  });

  it("shows the commands once where one of them names the marks of their block, or the text holds copies", async () => {
    stubFetch(() => new Response(null, { status: 404 }));
    const block = "## What ran\n\n| Command | Stands |\n| --- | --- |\n| `grep '<!-- commands -->\\|<!-- /commands -->' notes.md` | passed |\n| `cargo test` | failed |\n<!-- /commands -->\n";
    const cut = block.slice(block.indexOf("<!-- /commands -->") + "<!-- /commands -->".length);
    await show(`${shippedReceipt()}\n${cut}\n${block}\n<!-- commands -->\n${block}\n<!-- commands -->\n${block}`);
    openCommands();
    expect(await screen.findAllByText("cargo test")).toHaveLength(1);
  });

  it("opens a long list with the commands that ended badly", async () => {
    const many = Array.from({ length: 30 }, (_, index) => ({ shown: `step ${String(index + 1)}`, scope: "", attempts: [attempt(1794971400 + index, index === 28 ? "failed" : "passed", null, "")] }));
    stubFetch(({ url }) => (url.endsWith("/commands") ? Response.json({ groups: many, discrepancies: [] }) : new Response(null, { status: 404 })));
    await show(linking());
    openCommands();
    const ran = within(await screen.findByTestId("what-ran"));
    expect(ran.getAllByTestId("command-group")).toHaveLength(20);
    expect(ran.getAllByTestId("command-group")[0]).toHaveTextContent("step 29");
    fireEvent.click(ran.getByRole("button", { name: "Show all 30" }));
    expect(ran.getAllByTestId("command-group")).toHaveLength(30);
  });
});

describe("what an item promised, first in its receipt", () => {
  afterEach(() => vi.unstubAllGlobals());

  const PROMISED = ["The export keeps its heading.", "A reader finds the column by name.", "The old file still opens.", "The docs name the column."];
  const withCriteria: ShiftDetail = { ...SHIFT, items: SHIFT.items.map((item) => (item.id === "n2co" ? { ...item, criteria: PROMISED } : item)) };
  const answers = ["## Done criteria", "", "1. met — `npm test` passes, test \"keeps its heading\"", "2. Not met: the reader still looks", "   the column up by position.", "3. met", ""].join("\n");

  it("answers each criterion with its proof, and counts one with no proof or no answer as not checked", async () => {
    stubFetch(() => new Response(null, { status: 404 }));
    await show(shippedReceipt().replace("## What was delivered", `${answers}\n## What was delivered`), withCriteria);
    // The checklist is the first thing under the header, and the section is not drawn a second time.
    expect(partsOf().slice(0, 3)).toEqual(["header", "criteria", "summary"]);
    expect(partsOf().filter((part) => part === "criteria")).toHaveLength(1);
    const rows = screen.getAllByTestId("receipt-criterion");
    expect(rows.map((row) => row.getAttribute("data-answer"))).toEqual(["met", "not-met", "not-checked", "not-checked"]);
    expect(rows[0]).toHaveTextContent("Met1. The export keeps its heading.npm test passes, test \"keeps its heading\"");
    expect(rows[1]).toHaveTextContent("Not met2. A reader finds the column by name.the reader still looks the column up by position.");
    // "Met" with nothing to show for it, and a criterion the receipt never answers.
    expect(rows[2]).toHaveTextContent("Not checked3. The old file still opens.");
    expect(rows[3]).toHaveTextContent("Not checked4. The docs name the column.");
    expect(within(rows[2] ?? document.body).queryByTestId("criterion-proof")).toBeNull();
  });

  it("shows every line around the answers, and reads an answer written in bold", async () => {
    stubFetch(() => new Response(null, { status: 404 }));
    const section = "## Done criteria\n\nChecked on a copy.\n\n1. **Met.** The test passes.\n   - On Linux too.\n";
    await show(shippedReceipt().replace("## What was delivered", `${section}\n## What was delivered`));
    const criteria = screen.getByTestId("receipt-criteria");
    expect(within(criteria).getByTestId("receipt-criterion")).toHaveAttribute("data-answer", "met");
    expect(criteria).toHaveTextContent("Checked on a copy.");
    expect(criteria).toHaveTextContent("On Linux too.");
    cleanup();
    await show(shippedReceipt().replace("## What was delivered", "## Done criteria\n\nNothing could be checked.\n\n## What was delivered"));
    expect(screen.getByTestId("receipt-criteria")).toHaveTextContent("Nothing could be checked.");
  });

  it("numbers the steps and not the words before them, and keeps what stands under an output", async () => {
    stubFetch(() => new Response(null, { status: 404 }));
    await show("# 1. Item\n\n## Check it yourself\n\nIn a new project:\n\n- Open it.\n- Close it.\n\n## Outputs\n\n- The branch:\n  - `217ba9c` the fixture\n");
    expect(within(screen.getByTestId("receipt-steps")).getAllByRole("listitem").map((step) => step.textContent)).toEqual(["Open it.", "Close it."]);
    expect(screen.getByTestId("receipt-steps")).toHaveTextContent("In a new project:");
    expect(screen.getByTestId("receipt-outputs")).toHaveTextContent("217ba9c the fixture");
  });

  it("shows the criteria before any answer is written, and nothing for an item written as prose", async () => {
    stubFetch(() => new Response(null, { status: 404 }));
    await show(shippedReceipt(), withCriteria);
    expect(screen.getAllByTestId("receipt-criterion").map((row) => row.getAttribute("data-answer"))).toEqual(["not-checked", "not-checked", "not-checked", "not-checked"]);
    cleanup();
    await show(shippedReceipt());
    expect(screen.queryByTestId("receipt-criteria")).toBeNull();
    expect(partsOf()[1]).toBe("summary");
  });
});

describe("reviewing a finished item from its receipt", () => {
  afterEach(() => vi.unstubAllGlobals());

  const REVIEWED: ShiftDetail = {
    ...SHIFT,
    reviews: [
      {
        itemId: "n2co",
        receiptId: BASE,
        standing: "sent-back",
        open: 1,
        comments: [
          { id: "k3f9", kind: "question", by: "Mina", computer: "laptop", at: "2026-12-13 09:10 (UTC+04:00)", on: "Evidence — Login after", text: "Is this the new heading?", open: false, replies: [{ at: "2026-12-13 10:02 (UTC+04:00)", commit: "abc1234", text: "Yes, since the fix." }] },
          { id: "n1ot", kind: "note", by: "Mina", computer: "", at: "2026-12-13 09:12 (UTC+04:00)", on: "Evidence", text: "Nice picture.", open: false, replies: [] },
          { id: "r2eq", kind: "request", by: "Sam", computer: "", at: "2026-12-13 09:15 (UTC+04:00)", on: "Not verified", text: "Check it on Windows.", open: true, replies: [] },
        ],
        verdicts: [
          { verdict: "accepted", by: "Mina", computer: "laptop", at: "2026-12-13 11:00 (UTC+04:00)" },
          { verdict: "sent-back", by: "Sam", computer: "", at: "2026-12-13 12:00 (UTC+04:00)", reason: "The PDF still shows the old heading.", to: "the next shift", revision: "r4k2" },
        ],
      },
    ],
  };

  /** Answers the page's reads and records each review action it sends. */
  const serve = () => {
    const sent: unknown[] = [];
    stubFetch(({ url, method, body }) => {
      if (method === "POST" && url.endsWith(`/receipts/${BASE}/review`)) {
        sent.push(body);
        return Response.json({ review: null });
      }
      if (url === "/api/settings") return Response.json({ settings: { commentKind: "question" }, hasOwnBackground: false });
      if (url.endsWith("/plans")) return Response.json({ plans: [{ key: "later", name: "later" }, { key: "polish", name: "polish" }] });
      return new Response(null, { status: 404 });
    });
    return sent;
  };

  it("shows each comment under its section with its reply and commit, and every decision in order", async () => {
    serve();
    await show(shippedReceipt(), REVIEWED);
    const bar = within(screen.getByTestId("receipt-review"));
    expect(screen.getByTestId("receipt-review")).toHaveAttribute("data-standing", "sent-back");
    expect(bar.getByText("1 comment waits for the agent")).toBeInTheDocument();
    expect(bar.getAllByTestId("review-verdict").map((line) => line.getAttribute("data-verdict"))).toEqual(["accepted", "sent-back"]);
    expect(bar.getByText(/^Accepted by Mina \(laptop\), /)).toBeInTheDocument();
    expect(bar.getByText(/^Sent back by Sam, /)).toBeInTheDocument();
    expect(bar.getByText(/The PDF still shows the old heading\. The revision went to the project's drafts, for a later shift\./)).toBeInTheDocument();

    const under = (section: string) => within(screen.getByLabelText(section));
    const evidence = under("Evidence").getAllByTestId("receipt-comment");
    expect(evidence.map((comment) => [comment.getAttribute("data-kind"), comment.getAttribute("data-state")])).toEqual([["question", "resolved"], ["note", "kept"]]);
    expect(evidence[0]).toHaveTextContent("Mina (laptop) · ");
    expect(within(evidence[0] ?? document.body).getByTestId("comment-reply")).toHaveTextContent("resolved by abc1234Yes, since the fix.");
    expect(within(evidence[1] ?? document.body).queryByTestId("comment-reply")).toBeNull();
    expect(under("Not verified").getByTestId("receipt-comment")).toHaveAttribute("data-state", "open");
    // The review controls leave the receipt's own parts as they were.
    expect(partsOf().slice(0, 2)).toEqual(["header", "summary"]);
  });

  it("writes a comment on a section in the kind chosen, starting from the person's default", async () => {
    const sent = serve();
    await show(shippedReceipt(), REVIEWED);
    fireEvent.click(await screen.findByRole("button", { name: "Comment on Evidence" }));
    const form = within(screen.getByTestId("comment-form"));
    expect(form.getByText("About: Evidence")).toBeInTheDocument();
    // The person's setting makes a new comment a question.
    await waitFor(() => { expect(form.getByRole("combobox", { name: "What it is" })).toHaveValue("A question for the agent"); });
    fireEvent.change(form.getByRole("textbox", { name: "Your comment" }), { target: { value: "Which export is this?" } });
    fireEvent.click(form.getByRole("button", { name: "Add comment" }));
    await waitFor(() => { expect(sent).toHaveLength(1); });
    expect(sent[0]).toEqual({ action: "comment", kind: "question", on: "Evidence", text: "Which export is this?" });
  });

  it("takes no more words into a comment that is on its way", async () => {
    const sent = serve();
    await show(shippedReceipt(), REVIEWED);
    const release = holdRequests("POST");
    fireEvent.click(await screen.findByRole("button", { name: "Comment on Evidence" }));
    const field = screen.getByRole("textbox", { name: "Your comment" });
    fireEvent.change(field, { target: { value: "Which export is this?" } });
    expect(field).not.toHaveAttribute("readonly");
    fireEvent.click(screen.getByRole("button", { name: "Add comment" }));
    await waitFor(() => { expect(field).toHaveAttribute("readonly"); });
    release();
    await waitFor(() => { expect(sent).toHaveLength(1); });
    await waitFor(() => { expect(screen.queryByTestId("comment-form")).toBeNull(); });
  });

  it("quotes a selected line only in a comment on the section it stands in", async () => {
    serve();
    await show(shippedReceipt(), REVIEWED);
    const selectLine = () => window.getSelection()?.selectAllChildren(within(screen.getByLabelText("Not verified")).getByText(/The Windows path/));
    selectLine();
    fireEvent.click(screen.getByRole("button", { name: "Comment on Evidence" }));
    expect(screen.getByText("About: Evidence")).toBeInTheDocument();
    // The form that opened took the focus, and the selection with it.
    selectLine();
    fireEvent.click(screen.getByRole("button", { name: "Comment on Not verified" }));
    expect(screen.getByText("About: Not verified — The Windows path, no runner on this computer.")).toBeInTheDocument();
  });

  it("accepts an item, and sends one back only with a reason, to the place chosen", async () => {
    const sent = serve();
    await show(shippedReceipt(), REVIEWED);
    const bar = within(screen.getByTestId("receipt-review"));
    fireEvent.click(bar.getByRole("button", { name: "Accept" }));
    await waitFor(() => { expect(sent).toEqual([{ action: "accept" }]); });

    fireEvent.click(bar.getByRole("button", { name: "Send back" }));
    const form = within(screen.getByTestId("send-back-form"));
    expect(form.getByRole("button", { name: "Send it back" })).toBeDisabled();
    fireEvent.change(form.getByRole("textbox", { name: "Why it goes back" }), { target: { value: "The CSV is wrong too." } });
    // The drafts are where it goes unless the person says otherwise.
    expect(form.getByRole("combobox", { name: "Where the revision goes" })).toHaveValue("The project's drafts, for a later shift");
    fireEvent.click(form.getByRole("button", { name: "Send it back" }));
    await waitFor(() => { expect(sent).toHaveLength(2); });
    expect(sent[1]).toEqual({ action: "send-back", reason: "The CSV is wrong too.", to: "next" });
  });

  it("sends an item back into a plan picked from the list or named anew, and into a running shift only while one runs", async () => {
    const sent = serve();
    await show(shippedReceipt(), { ...REVIEWED, state: SHIFT_STATES.ended });
    fireEvent.click(screen.getByRole("button", { name: "Send back" }));
    const form = within(screen.getByTestId("send-back-form"));
    fireEvent.change(form.getByRole("textbox", { name: "Why it goes back" }), { target: { value: "The CSV is wrong too." } });
    fireEvent.click(form.getByRole("combobox", { name: "Where the revision goes" }));
    expect((await screen.findAllByRole("option")).map((option) => option.textContent)).toEqual(["The project's drafts, for a later shift", "Into a plan"]);
    fireEvent.click(screen.getByRole("option", { name: "Into a plan" }));
    expect(form.getByRole("button", { name: "Send it back" })).toBeDisabled();
    fireEvent.click(await form.findByRole("combobox", { name: "Plan" }));
    fireEvent.click(await screen.findByRole("option", { name: "polish" }));
    fireEvent.click(form.getByRole("button", { name: "Send it back" }));
    await waitFor(() => { expect(sent).toEqual([{ action: "send-back", reason: "The CSV is wrong too.", to: "plan", plan: "polish" }]); });
  });

  it("says why Nightshift did not take a decision, and keeps what was written", async () => {
    stubFetch(({ url, method }) => {
      if (method === "POST") return Response.json({ error: SHIFT_ERROR_CODES.actionFailed, detail: "The review file cannot be written." }, { status: HTTP_STATUS.conflict });
      if (url === "/api/settings") return Response.json({ settings: { commentKind: "note" }, hasOwnBackground: false });
      return new Response(null, { status: 404 });
    });
    await show(shippedReceipt(), REVIEWED);
    fireEvent.click(screen.getByRole("button", { name: "Send back" }));
    const form = within(screen.getByTestId("send-back-form"));
    fireEvent.change(form.getByRole("textbox", { name: "Why it goes back" }), { target: { value: "The CSV is wrong too." } });
    fireEvent.click(form.getByRole("button", { name: "Send it back" }));
    expect(await form.findByRole("alert")).toHaveTextContent("Nightshift did not do that. The review file cannot be written.");
    expect(form.getByRole("textbox", { name: "Why it goes back" })).toHaveValue("The CSV is wrong too.");
  });

  it("leaves a filed shift's receipt closed, and an open item with nothing to accept", async () => {
    serve();
    await show(shippedReceipt(), { ...REVIEWED, archive: "2026-11-18", place: "filed" });
    expect(within(screen.getByTestId("receipt-review")).queryByRole("button", { name: "Accept" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Comment on Evidence" })).toBeNull();
    expect(screen.getAllByTestId("receipt-comment")).toHaveLength(3);
    cleanup();
    await show(shippedReceipt(), { ...REVIEWED, items: REVIEWED.items.map((item) => ({ ...item, state: ITEM_STATES.open })) });
    expect(screen.queryByTestId("receipt-review")).toBeNull();
  });
});
