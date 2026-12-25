import type { RuleSetting, RuleSettingField } from "@contracts/plans";
import { type FolderListing, PROJECT_PATHS } from "@contracts/projects";
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { agentOf, overviewOf } from "../../../../test/agents";
import { stubFetch } from "../../../../test/fetch-stub";
import { renderWithProviders } from "../../../../test/render";
import { ruleSetting } from "../../../../test/rule-settings";
import type { Save } from "./field";
import { SettingField } from "./SettingField";

const field = (name: string, over: Partial<RuleSettingField> = {}): RuleSettingField => ({ name, kind: "text", choices: [], minimum: null, required: false, description: "", ...over });

const HARBOR = "/home/me/work/harbor";
/** The folder every path is picked in: one folder of the project's records, and a file of the person's home. */
const LISTING: FolderListing = {
  path: HARBOR,
  parent: "/home/me/work",
  home: "/home/me",
  entries: [{ name: "filed", path: `${HARBOR}/.nightshift/filed`, hasNightshift: false }],
  files: [{ name: "receipt.md", path: "/home/me/receipt.md" }],
};

/** Shows the field of a setting, and records each value it saves. */
const open = (name: string, over: Partial<RuleSetting>) => {
  const saved: unknown[] = [];
  const save: Save = (value, done) => {
    saved.push(value);
    done?.();
  };
  const router = createMemoryRouter([{ path: "/", element: <SettingField projectId="p1" setting={ruleSetting(name, over)} label="It" disabled={false} refusal={null} onSave={save} /> }]);
  renderWithProviders(<RouterProvider router={router} />);
  return saved;
};

describe("the field of a setting", () => {
  beforeEach(() => {
    stubFetch(({ url }) => {
      if (url === "/api/agents") return Response.json(overviewOf(["claude", "codex"]));
      if (url.startsWith(PROJECT_PATHS.folders)) return Response.json(LISTING);
      if (url.startsWith("/api/agents/")) return Response.json(agentOf(url.endsWith("codex") ? "codex" : "claude", ["one"]));
      return new Response(null, { status: 404 });
    });
  });
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("adds, changes and takes off a word, and keeps one already on the list from being added twice", async () => {
    const saved = open("planRoom.blockedTools", { kind: "words", value: ["Write", "Edit"] });
    const added = await screen.findByRole("textbox", { name: "New entry: It" });
    await userEvent.type(added, "Edit{Enter}");
    expect(screen.getByText("Edit is on the list already.")).toBeInTheDocument();
    expect(saved).toEqual([]);
    await userEvent.clear(added);
    await userEvent.type(added, " Bash* {Enter}");
    await userEvent.clear(screen.getByRole("textbox", { name: "Write" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Write" }), "Notebook*{Enter}");
    await userEvent.click(screen.getByRole("button", { name: "Take Edit off" }));
    expect(saved).toEqual([["Write", "Edit", "Bash*"], ["Notebook*", "Edit"], ["Write"]]);
  });

  it("puts the words of an ordered list in another order", async () => {
    const saved = open("handoff.sections", { kind: "picks", ordered: true, choices: ["items", "next", "usage"], value: ["items", "next"] });
    await userEvent.click(await screen.findByRole("button", { name: "Move What comes next up" }));
    expect(saved).toEqual([["next", "items"]]);
  });

  it("writes a row with its fields: a wrong number is said beside it, and an empty field is left out", async () => {
    const fields = [field("category", { kind: "choice", choices: ["runtimeLogs"], required: true }), field("maxAgeDays", { kind: "number", minimum: 0 }), field("scope")];
    const kept = { category: "runtimeLogs", maxAgeDays: 30 };
    const saved = open("retention.policies", { kind: "rows", fields, value: [kept] });
    await userEvent.click(await screen.findByRole("button", { name: "Add" }));
    const form = within(screen.getByTestId("setting-entry-form"));
    await userEvent.type(form.getByRole("textbox", { name: "Oldest, in days" }), "-4");
    await userEvent.click(form.getByRole("button", { name: "Save" }));
    expect(form.getByText("Fill this in first.")).toBeInTheDocument();
    expect(form.getByText("Enter a whole number, 0 or more.")).toBeInTheDocument();
    expect(saved).toEqual([]);

    await userEvent.click(form.getByRole("combobox", { name: /What it is about/ }));
    await userEvent.click(await screen.findByRole("option", { name: "Logs of scheduled runs" }));
    await userEvent.clear(form.getByRole("textbox", { name: "Oldest, in days" }));
    await userEvent.type(form.getByRole("textbox", { name: "Oldest, in days" }), "7");
    await userEvent.click(form.getByRole("button", { name: "Save" }));
    expect(saved).toEqual([[kept, { category: "runtimeLogs", maxAgeDays: 7 }]]);
  });

  it("keeps the entry being written, and every other, when the list changes in another tab", async () => {
    const saved: unknown[] = [];
    const entry = (command: string) => ({ command });
    const Changing = () => {
      const [value, setValue] = useState<RuleSetting["value"]>({ first: entry("one"), mine: entry("two"), last: entry("three") });
      return (
        <>
          <button type="button" onClick={() => { setValue({ mine: entry("two"), last: entry("three"), added: entry("four") }); }}>Another tab saves</button>
          <SettingField projectId="p1" setting={ruleSetting("agents.custom", { kind: "entries", fields: [field("command", { required: true })], value })} label="It" disabled={false} refusal={null} onSave={(next) => { saved.push(next); }} />
        </>
      );
    };
    renderWithProviders(<Changing />);
    await userEvent.click(await screen.findByRole("button", { name: "Change mine · Command: two" }));
    await userEvent.type(screen.getByRole("textbox", { name: /^Command/ }), " --now");
    await userEvent.click(screen.getByRole("button", { name: "Another tab saves" }));
    await userEvent.click(within(screen.getByTestId("setting-entry-form")).getByRole("button", { name: "Save" }));
    expect(saved).toEqual([{ mine: entry("two --now"), last: entry("three"), added: entry("four") }]);
  });

  it("adds a folder beside one added in another tab while it was picked", async () => {
    const saved: unknown[] = [];
    const Changing = () => {
      const [value, setValue] = useState<RuleSetting["value"]>(["docs"]);
      return (
        <>
          <button type="button" onClick={() => { setValue(["docs", "notes"]); }}>Another tab saves</button>
          <SettingField projectId="p1" setting={ruleSetting("some.folders", { kind: "paths", path: "folder", pathFrom: `${HARBOR}/.nightshift`, value })} label="It" disabled={false} refusal={null} onSave={(next) => { saved.push(next); }} />
        </>
      );
    };
    renderWithProviders(<RouterProvider router={createMemoryRouter([{ path: "/", element: <Changing /> }])} />);
    await userEvent.click(await screen.findByRole("button", { name: "Add a folder" }));
    const row = within(await screen.findByTestId("folder-row"));
    fireEvent.click(screen.getByText("Another tab saves"));
    await userEvent.click(row.getByRole("button", { name: /^Add / }));
    expect(saved).toEqual([["docs", "notes", "filed"]]);
  });

  it("writes an entry under its name, with the block one of its fields belongs to", async () => {
    const fields = [field("command", { required: true }), field("usage.format", { kind: "choice", choices: ["json-line"] })];
    const saved = open("agents.custom", { kind: "entries", fields, value: { mine: { command: "mine {prompt}" } } });
    await userEvent.click(await screen.findByRole("button", { name: "Add" }));
    const form = within(screen.getByTestId("setting-entry-form"));
    await userEvent.type(form.getByRole("textbox", { name: /^Name/ }), "helper");
    await userEvent.type(form.getByRole("textbox", { name: /^Command/ }), "helper --now");
    await userEvent.click(form.getByRole("combobox", { name: "How it reports tokens" }));
    await userEvent.click(await screen.findByRole("option", { name: "In JSON, on the last line it prints" }));
    await userEvent.click(form.getByRole("button", { name: "Save" }));
    expect(saved).toEqual([{ mine: { command: "mine {prompt}" }, helper: { command: "helper --now", usage: { format: "json-line" } } }]);
  });

  it("says how often the checks run as a number and what it counts", async () => {
    const saved = open("shift.verificationEvery", { kind: "text", value: "3 items" });
    await userEvent.click(await screen.findByRole("combobox", { name: "What the number counts" }));
    await userEvent.click(await screen.findByRole("option", { name: "minutes" }));
    const count = screen.getByRole("textbox", { name: "It" });
    await userEvent.clear(count);
    await userEvent.type(count, "5{Enter}");
    expect(saved).toEqual(["3 minutes", "5 items"]);
  });

  it("writes a picked folder from the folder its setting is read from", async () => {
    const saved = open("archive.root", { kind: "text", path: "folder", pathFrom: `${HARBOR}/.nightshift`, value: "" });
    await userEvent.click(await screen.findByRole("button", { name: "Choose it on the disk: It" }));
    await userEvent.click(within(await screen.findByTestId("folder-row")).getByRole("button", { name: /^Add / }));
    expect(saved).toEqual(["filed"]);
  });

  it("writes a picked file outside the project in full where the setting takes no shorter form", async () => {
    const saved = open("handoff.templatePath", { kind: "text", path: "file", pathFrom: HARBOR, value: "" });
    await userEvent.click(await screen.findByRole("button", { name: "Choose it on the disk: It" }));
    await userEvent.click(within(await screen.findByTestId("file-row")).getByRole("button", { name: /^Add / }));
    expect(saved).toEqual(["/home/me/receipt.md"]);
  });

  it("picks the agent of a role, whose model and effort are then its own to choose", async () => {
    const saved = open("agents.builder", { kind: "seat", value: { host: "claude", model: "one", effort: "" } });
    const agent = await screen.findByRole("combobox", { name: "Agent: It" });
    await waitFor(() => { expect(agent).toHaveValue("claude"); });
    await userEvent.click(agent);
    await userEvent.click(await screen.findByRole("option", { name: "codex" }));
    expect(saved).toEqual([{ host: "codex", model: "", effort: "" }]);
  });

  it("offers an agent the project added, which runs its own command and has no model to pick", async () => {
    const saved = open("agents.reviewer", { kind: "seat", choices: ["helper", "second"], value: { host: "helper", model: "", effort: "" } });
    const agent = await screen.findByRole("combobox", { name: "Agent: It" });
    expect(agent).toHaveValue("helper");
    await userEvent.click(agent);
    await userEvent.click(await screen.findByRole("option", { name: "second" }));
    expect(saved).toEqual([{ host: "second", model: "", effort: "" }]);
    expect(screen.queryByRole("status")).toBeNull();
    expect(screen.queryByRole("combobox", { name: "Model: It" })).toBeNull();
  });
});
