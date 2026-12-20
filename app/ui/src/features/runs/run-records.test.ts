import type { RunDetail } from "@contracts/runs";
import { EVIDENCE_KINDS, ITEM_STATES, RECEIPT_KINDS, RUN_PLACES, RUN_ROLES, RUN_STATES } from "@contracts/runs";
import { describe, expect, it } from "vitest";
import { evidenceGroups } from "./run-records";

const RECEIPTS = ".nightshift/runs/night/receipts";

const run: RunDetail = {
  id: "night",
  place: RUN_PLACES.live,
  archive: null,
  filedOn: null,
  role: RUN_ROLES.shift,
  lane: null,
  parentId: null,
  itemId: null,
  state: RUN_STATES.armed,
  title: "Night",
  open: 1,
  ticked: 1,
  stopped: 0,
  openItemId: "bb22",
  tokens: { input: 0, cacheWrite: 0, cacheRead: 0, output: 0, reasoning: 0 },
  models: [],
  time: { workingSeconds: 0, pausedSeconds: 0 },
  snags: null,
  messages: null,
  shiftLog: null,
  helpers: [],
  checks: [], checking: null,
  review: { findings: [], first: [], recordedOrder: false },
  reviews: [],
  attempts: [],
  waitingChanges: [],
  items: [
    { number: 1, id: "aa11", title: "First.", state: ITEM_STATES.ticked, receiptId: "01-first-aa11", criteria: [], worker: null },
    { number: 2, id: "bb22", title: "Second.", state: ITEM_STATES.open, receiptId: "02-second-bb22", criteria: [], worker: null },
  ],
  receipts: [
    { id: "02-second-bb22", itemId: "bb22", path: `${RECEIPTS}/02-second-bb22.md`, kind: RECEIPT_KINDS.receipt },
    { id: "01-first-aa11", itemId: "aa11", path: `${RECEIPTS}/01-first-aa11.md`, kind: RECEIPT_KINDS.receipt },
  ],
  evidence: [
    { id: "e1", path: `${RECEIPTS}/02-second-bb22/after.png`, kind: EVIDENCE_KINDS.file },
    { id: "e2", path: `${RECEIPTS}/loose/notes.txt`, kind: EVIDENCE_KINDS.file },
    { id: "e3", path: `${RECEIPTS}/01-first-aa11/before.png`, kind: EVIDENCE_KINDS.file },
    { id: "e4", path: `${RECEIPTS}/02-second-bb22/before.png`, kind: EVIDENCE_KINDS.file },
  ],
};

describe("a run's evidence", () => {
  it("sits under the receipt whose folder holds it, in the items' order, with a folder of no receipt last", () => {
    const groups = evidenceGroups(run);
    expect(groups.map((group) => [group.receipt?.id ?? null, group.files.map((file) => file.id)])).toEqual([
      ["01-first-aa11", ["e3"]],
      ["02-second-bb22", ["e1", "e4"]],
      [null, ["e2"]],
    ]);
  });
});
