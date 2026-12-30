import type { ShiftItem } from "@contracts/shifts";
import type { AllowanceReading, TimelineEvent, TimelineKind, TimelineRecord, TimelineResponse } from "@contracts/timeline";
import type { CastSeat } from "./cast";

/**
 * A shift whose records say everything the scenes can show. Item 1 goes through a review with a serious
 * finding, a replacement Builder, an approval, a failed merge and the merge. Item 2 has three candidates
 * judged by three Judges, 2 to 1. Items 1 and 2 draw on one Claude allowance, item 3 on a Codex one that
 * runs out, is refreshed and goes on.
 */
export const TOLD_ITEMS: ShiftItem[] = [
  { number: 1, id: "a1aa", title: "Draw the export.", state: "open", closing: null, ownerMarked: false, receiptId: null, criteria: [], builder: null },
  { number: 2, id: "b2bb", title: "Choose a layout.", state: "open", closing: null, ownerMarked: false, receiptId: null, criteria: [], builder: null },
  { number: 3, id: "c3cc", title: "Name the files.", state: "open", closing: null, ownerMarked: false, receiptId: null, criteria: [], builder: null },
];

export const toldAt = (time: string): number => Date.parse(`2026-12-01T${time}:00Z`);
const iso = (time: string): string => new Date(toldAt(time)).toISOString();

const moment = (time: string, kind: TimelineKind, itemId: string | null = null, extra: Partial<TimelineEvent> = {}): TimelineEvent => ({
  id: `${kind}:${itemId ?? ""}:${extra.role ?? ""}${String(extra.number ?? "")}:${time}`, kind, at: iso(time), itemId, decisionId: null, title: null, role: null, number: null, failed: false, left: null, said: null, ...extra,
});
const helper = { role: "builder" } as const;
const review = { role: "reviewer" } as const;
const attempt = (number: number) => ({ role: "builder", number }) as const;
const judge = (number: number) => ({ role: "judge", number }) as const;

export const TOLD_EVENTS: TimelineEvent[] = [
  moment("20:00", "start"),
  moment("20:01", "agent-joined", "a1aa", helper),
  moment("20:02", "agent-joined", "b2bb", attempt(1)),
  moment("20:02", "agent-joined", "b2bb", attempt(2)),
  moment("20:02", "agent-joined", "b2bb", attempt(3)),
  moment("20:03", "agent-joined", "c3cc", helper),
  moment("20:11", "agent-joined", "a1aa", review),
  moment("20:30", "agent-joined", "b2bb", judge(1)),
  moment("20:30", "agent-joined", "b2bb", judge(2)),
  moment("20:30", "agent-joined", "b2bb", judge(3)),
  moment("20:55", "revival", null),
  moment("20:56", "agent-joined", "c3cc", helper),
];

type Who = Pick<TimelineRecord, "role" | "number">;
type Told<R = TimelineRecord> = R extends TimelineRecord ? Omit<R, "id" | "at" | "itemId" | "role" | "number"> : never;
const told = (time: string, itemId: string, { role, number }: Who, what: Told): TimelineRecord => ({ id: `${what.kind}:${itemId}:${time}:${role ?? ""}${String(number ?? "")}:${JSON.stringify(what)}`, at: iso(time), itemId, role, number, ...what });
const LEADS: Who = { role: null, number: null };
const BUILDS: Who = { role: "builder", number: null };
const READS: Who = { role: "reviewer", number: null };

const revisions = (candidate: number) => ({ repo: `c${String(candidate)}-1` });
const votes = (time: string, number: number, choice: number, candidates: readonly number[] = [1, 2, 3]) =>
  told(time, "b2bb", judge(number), { kind: "competition-step", step: { kind: "ballot", ballot: { judge: number, examined: candidates.map((number) => ({ number, revisions: revisions(number) })), choice } } });
const presents = (time: string, candidate: number) => told(time, "b2bb", attempt(candidate), { kind: "competition-step", step: { kind: "presented", candidate, revisions: revisions(candidate) } });

const CLAUDE = { host: "claude", connection: null, account: "6f1c2a9b0d3e4f58", limit: "", window: "five-hour", remainingPercent: null, resetsAt: null, availability: "available" } as const satisfies AllowanceReading;
const CODEX = { host: "codex", connection: null, account: "0a1b2c3d4e5f6071", limit: "", window: "five-hour", remainingPercent: 35, resetsAt: iso("20:50"), availability: "available" } as const satisfies AllowanceReading;
const reads = (time: string, itemId: string, who: Who, reading: AllowanceReading) => told(time, itemId, who, { kind: "allowance", reading });

export const TOLD_RECORDS: TimelineRecord[] = [
  reads("20:01", "a1aa", BUILDS, { ...CLAUDE, remainingPercent: 80, resetsAt: iso("23:00") }),
  reads("20:02", "b2bb", attempt(1), { ...CLAUDE, window: "weekly", remainingPercent: 64 }),
  reads("20:02", "b2bb", attempt(2), { ...CLAUDE, window: null, availability: "unknown" }),
  reads("20:03", "c3cc", BUILDS, CODEX),
  told("20:03", "b2bb", LEADS, { kind: "competition", strategy: "majority", candidates: [1, 2, 3], judges: [1, 2, 3] }),
  told("20:10", "a1aa", BUILDS, { kind: "review", step: "finished" }),
  told("20:14", "a1aa", READS, { kind: "review", step: "findings", serious: true }),
  told("20:15", "a1aa", READS, { kind: "review", step: "changesRequested" }),
  told("20:16", "a1aa", BUILDS, { kind: "review", step: "fixStarted" }),
  told("20:20", "a1aa", BUILDS, { kind: "review", step: "fixed" }),
  told("20:21", "a1aa", READS, { kind: "review", step: "askedAgain" }),
  reads("20:22", "a1aa", BUILDS, { ...CLAUDE, remainingPercent: 52, resetsAt: iso("23:00") }),
  told("20:25", "a1aa", READS, { kind: "review", step: "approved" }),
  told("20:26", "a1aa", LEADS, { kind: "review", step: "mergeFailed" }),
  told("20:28", "a1aa", LEADS, { kind: "review", step: "integrated" }),
  presents("20:31", 1),
  presents("20:32", 2),
  presents("20:33", 3),
  votes("20:36", 1, 2),
  votes("20:37", 2, 1),
  votes("20:38", 3, 2),
  told("20:39", "b2bb", LEADS, { kind: "competition-step", step: { kind: "counted", outcome: { finding: "won", winner: 2, tied: [], authority: "verdict", needed: 2, rounds: [{ totals: [{ candidate: 1, votes: 1 }, { candidate: 2, votes: 2 }, { candidate: 3, votes: 0 }], eliminated: null, transfers: [] }], missing: [], setAside: [] } } }),
  reads("20:40", "c3cc", BUILDS, { ...CODEX, remainingPercent: 0, availability: "limited" }),
  told("20:41", "b2bb", LEADS, { kind: "competition-step", step: { kind: "verdict", choice: { by: "vote", winner: 2, parts: [] } } }),
  reads("20:54", "c3cc", BUILDS, { ...CODEX, remainingPercent: 100, resetsAt: iso("23:54") }),
];

const seat = (itemId: string, role: CastSeat["role"], number: number | null, host: string, model: string, character: CastSeat["character"] = null): CastSeat => ({ from: toldAt("20:00") / 1000, to: null, itemId, role, number, host, connection: null, model, subagent: false, character });
const [OPUS, GPT] = ["claude-opus-5-5", "gpt-5.5"];

export const TOLD_SEATS: CastSeat[] = [
  seat("a1aa", "builder", null, "claude", OPUS),
  seat("a1aa", "reviewer", null, "claude", OPUS, { name: "Sunny", mark: "☀", expression: "cheerful" }),
  ...[1, 2, 3].map((number) => seat("b2bb", "builder", number, "claude", OPUS)),
  seat("b2bb", "judge", 1, "codex", GPT, { name: "Inspector", mark: "IN", expression: "inspector" }),
  ...[2, 3].map((number) => seat("b2bb", "judge", number, "claude", OPUS)),
  seat("c3cc", "builder", null, "codex", GPT),
];

/** The person's own characters, as their marks are read when the shift is shown. */
export const TOLD_CHARACTERS = [
  { id: "Sunny", name: "Sunny", avatar: "☀", example: null },
  { id: "Inspector", name: "Inspector", avatar: "IN", example: "inspector" },
];

export const TOLD_TIMELINE: TimelineResponse = { projectId: "p1", shiftId: "2026-12-01~choose-a-layout", events: TOLD_EVENTS, decisions: { parked: 0, answered: 0 }, after: {}, seats: TOLD_SEATS.map((each) => ({ ...each, character: each.character == null ? null : { id: each.character.name, name: each.character.name } })), records: TOLD_RECORDS };

const CROWD_HOSTS = [["claude", OPUS], ["codex", GPT], ["cursor", "grok-4.7"], ["antigravity", "gemini-3.1-pro"]] as const;
const CROWD_AT = "20:30";
/** Who sits down one after another: a Builder, an item with its Judges, then a second Builder and its Reviewer. */
const CROWD = [["a1aa", BUILDS], ["b2bb", attempt(1)], ["b2bb", attempt(2)], ["b2bb", judge(1)], ["b2bb", judge(2)], ["b2bb", judge(3)], ["c3cc", BUILDS], ["c3cc", READS]] as const;

/** A shift with `agents` of them at work besides the Coordinator, spread over `allowances` hosts, and one agent whose allowance nobody knows once there are several. */
export const crowdOf = (agents: number, allowances: number): TimelineResponse => {
  const crew = CROWD.slice(0, agents);
  const hostOf = (index: number): readonly [string, string] => CROWD_HOSTS[index % allowances] ?? CROWD_HOSTS[0];
  return {
    ...TOLD_TIMELINE,
    events: [moment("20:00", "start"), ...crew.map(([itemId, who]) => moment("20:01", "agent-joined", itemId, who))],
    seats: crew.map(([itemId, { role, number }], index) => ({ ...seat(itemId, role, number, hostOf(index)[0], hostOf(index)[1]), character: null })),
    records: [
      ...crew.slice(0, Math.max(1, agents - 1)).flatMap(([itemId, who], index) => ["five-hour", "weekly"].map((window, place) =>
        reads(CROWD_AT, itemId, who, { host: hostOf(index)[0], connection: null, account: `account-${String(index % allowances)}`, limit: "", window, remainingPercent: 88 - (index % allowances) * 21 - place * 9, resetsAt: iso("23:40"), availability: "available" }))),
      ...(agents < 5 ? [] : [told(CROWD_AT, "b2bb", LEADS, { kind: "competition", strategy: "majority", candidates: [1, 2], judges: [1, 2, 3] }), presents("20:31", 1), presents("20:32", 2), votes("20:36", 1, 2, [1, 2]), votes("20:37", 2, 1, [1, 2])]),
    ],
  };
};

const MINUTE_MS = 60_000;

/**
 * What a shift that has gone on for days holds before `toldAt("20:00")`: `rounds` of work, two minutes
 * apart, each with an agent that comes, spends some of its allowance, is read, and goes.
 */
export const pastOf = (rounds: number): Pick<TimelineResponse, "events" | "records"> => {
  const turns = Array.from({ length: rounds }, (_, round) => {
    const from = toldAt("20:00") - (rounds - round) * 2 * MINUTE_MS;
    const itemId = TOLD_ITEMS[round % TOLD_ITEMS.length]?.id ?? "";
    const when = (second: number): string => new Date(from + second * 1000).toISOString();
    const event = (second: number, kind: TimelineKind, who: Who): TimelineEvent => ({ ...moment("20:00", kind, itemId, who), id: `past:${kind}:${who.role ?? ""}:${String(round)}`, at: when(second) });
    const record = (second: number, who: Who, what: Told): TimelineRecord => ({ ...told("20:00", itemId, who, what), id: `past:${what.kind}:${String(second)}:${String(round)}`, at: when(second) });
    return {
      events: [event(0, "agent-joined", BUILDS), event(40, "agent-ended", BUILDS), event(50, "agent-joined", READS), event(80, "agent-ended", READS)],
      records: [
        record(20, BUILDS, { kind: "allowance", reading: { ...CLAUDE, account: "account-0", remainingPercent: 100 - (round % 100), resetsAt: iso("23:40") } }),
        record(70, READS, { kind: "review", step: round % 3 === 0 ? "changesRequested" : "approved" }),
      ],
    };
  });
  return { events: turns.flatMap(({ events }) => events), records: turns.flatMap(({ records }) => records) };
};
