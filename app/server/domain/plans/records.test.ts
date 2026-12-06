import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { isNotice, linkReceipt, parseDecision, parsePlan, parseWorkers, receiptItemId } from "./records.js";

const harbor = fileURLToPath(new URL("../../../fixtures/harbor/.nightshift", import.meta.url));

const read = (path: string) => readFile(join(harbor, path), "utf8");

describe("plan and decision records", () => {
  it("reads a waiting plan, its contract, its items and its record", async () => {
    const plan = parsePlan("label-the-folders", await read("staging/plans/label-the-folders.md"), await read("staging/records/label-the-folders.md"));
    expect(plan.name).toBe("Label the folders");
    expect(plan.contract.startsWith("# Punch List — Label the folders")).toBe(true);
    expect(plan.contract.includes("## Plan")).toBe(true);
    expect(plan.contract.includes("## Items")).toBe(false);
    expect(plan.items.map((item) => [item.id, item.title, item.state, item.worker, item.review])).toEqual([
      ["f1nm", "1. Name each file from its title.", "open", null, null],
      ["s2kp", "2. Skip a note with no title.", "open", null, null],
    ]);
    expect(plan.record).toContain("Mina Chen");
    const retry = parsePlan("retry-a-failed-export", await read("staging/plans/retry-a-failed-export.md"), null);
    expect(retry.items.map((item) => item.id)).toEqual(["p3th", "r4ty"]);
  });

  it("reads the worker line a shift would read", async () => {
    const plan = parsePlan("export-notes", await read("archive/2026-11-18/runs/export-notes/punch-list.md"), null);
    const item = plan.items.find((entry) => entry.id === "n2co");
    expect(item?.state).toBe("ticked");
    expect(item?.worker).toEqual({ host: "cursor" });
    expect(item?.review).toBeNull();
  });

  it("reads an open decision and the receipt of its item, and skips a notice", async () => {
    const open = parseDecision("inbox/decisions/keep-the-column-name-k7qm.md", await read("inbox/decisions/keep-the-column-name-k7qm.md"));
    const notice = parseDecision(
      "archive/2026-11-18/runs/export-notes/inbox/decisions/notice-revived-the-shift-n4rv.md",
      await read("archive/2026-11-18/runs/export-notes/inbox/decisions/notice-revived-the-shift-n4rv.md"),
    );
    const answered = parseDecision(
      "runs/tidy-logs/inbox/decisions/ship-the-tidy-pass-tonight-a9ns.md",
      await read("runs/tidy-logs/inbox/decisions/ship-the-tidy-pass-tonight-a9ns.md"),
    );
    expect(open).toMatchObject({ id: "k7qm", title: "Keep the column name", status: "open", run: "export-notes", item: "n2co", notice: false });
    expect(open?.text).toBe('The notes already use "Title" as the column heading. Renaming it would break the one reader.\n\n**Default:** keep the heading.\n**Rollback:** rename the column and update the reader.');
    expect(notice?.notice).toBe(true);
    expect(notice?.status).toBe("open");
    expect(isNotice("decision", notice?.title ?? "")).toBe(true);
    expect(answered).toMatchObject({ id: "a9ns", status: "approved", notice: false });
    const receipt = "archive/2026-11-18/runs/export-notes/receipts/02-keep-the-column-heading-n2co.md";
    expect(receiptItemId("02-keep-the-column-heading-n2co.md")).toBe("n2co");
    expect(receiptItemId("README.md")).toBeNull();
    expect(open).toBeDefined();
    if (open === undefined) return;
    expect(linkReceipt(open, [{ itemId: "n2co", path: receipt }, { itemId: "n2co", path: "runs/other/receipts/02-other-n2co.md" }])).toBe(receipt);
  });

  it("reads the three worker defaults and nothing else", async () => {
    expect(parseWorkers(await read("rules.json"))).toEqual({
      coordinator: { host: "", model: "", effort: "" },
      helper: { host: "", model: "", effort: "" },
      reviewer: { host: "", model: "", effort: "" },
    });
  });
});
