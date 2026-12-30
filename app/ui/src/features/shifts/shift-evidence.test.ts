import type { ShiftDetail } from "@contracts/shifts";
import { EVIDENCE_KINDS, ITEM_STATES, RECEIPT_KINDS, SHIFT_PLACES, AGENT_ROLES, SHIFT_STATES } from "@contracts/shifts";
import { describe, expect, it } from "vitest";
import { evidenceGroups } from "./shift-evidence";

const RECEIPTS = ".nightshift/shifts/night/receipts";

const shift: ShiftDetail = {
  id: "night",
  place: SHIFT_PLACES.live,
  archive: null,
  filedOn: null,
  role: AGENT_ROLES.coordinator,
  number: null,
  parentId: null,
  itemId: null,
  state: SHIFT_STATES.armed,
  title: "Night",
  open: 1,
  ticked: 1,
  stopped: 0,
  closed: 0,
  openItemId: "bb22",
  tokens: { input: 0, cacheWrite: 0, cacheRead: 0, output: 0, reasoning: 0 },
  models: [],
  time: { workingSeconds: 0, pausedSeconds: 0 }, itemTitles: [], pause: null, leaves: null, carried: [],
  snags: null,
  messages: null,
  shiftLog: null,
  agents: [],
  checks: [], checking: null,
  review: { findings: [], first: [], recordedOrder: false },
  reviews: [],
  agentReviews: [],
  competitions: [],
  waitingChanges: [],
  items: [
    { number: 1, id: "aa11", title: "First.", state: ITEM_STATES.ticked, closing: null, ownerMarked: false, receiptId: "01-first-aa11", criteria: [], builder: null },
    { number: 2, id: "bb22", title: "Second.", state: ITEM_STATES.open, closing: null, ownerMarked: false, receiptId: "02-second-bb22", criteria: [], builder: null },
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

describe("a shift's evidence", () => {
  it("sits under the receipt whose folder holds it, in the items' order, with a folder of no receipt last", () => {
    const groups = evidenceGroups(shift);
    expect(groups.map((group) => [group.receipt?.id ?? null, group.files.map((file) => file.id)])).toEqual([
      ["01-first-aa11", ["e3"]],
      ["02-second-bb22", ["e1", "e4"]],
      [null, ["e2"]],
    ]);
  });
});
