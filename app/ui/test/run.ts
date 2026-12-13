import type { RunDetail } from "@contracts/runs";
import { RUN_PLACES, RUN_ROLES, RUN_STATES } from "@contracts/runs";

/** A run with nothing in it, for a test to fill with what it is about. */
export const emptyRun = (id: string, over: Partial<RunDetail> = {}): RunDetail => ({
  id,
  place: RUN_PLACES.live,
  archive: null,
  filedOn: null,
  role: RUN_ROLES.shift,
  parentId: null,
  itemId: null,
  state: RUN_STATES.ended,
  title: id,
  open: 0,
  ticked: 0,
  stopped: 0,
  openItemId: null,
  tokens: { input: 0, cacheWrite: 0, cacheRead: 0, output: 0, reasoning: 0 },
  models: [],
  time: { workingSeconds: 0, pausedSeconds: 0 },
  items: [],
  receipts: [],
  evidence: [],
  snags: null,
  messages: null,
  shiftLog: null,
  helpers: [],
  checks: [],
  review: { findings: [], first: [], recordedOrder: false },
  reviews: [],
  ...over,
});
