import { describe, expect, it } from "vitest";
import { attribute, rollUp, rollUpFiltered } from "./roll-up.js";
import { dedupeSessions, parseSessionLine, sessionLinesFromReceipt, usageOf } from "./sessions.js";

const line = (input: string, extra = ""): string =>
  `shift 1 2 10 ${input} 4 ticked paused=0 host=claude/claude-sonnet run=one ${extra}`.trim();

describe("session lines", () => {
  it("reads the figures the line reports and leaves out the ones it does not", () => {
    const session = parseSessionLine(
      "a11ce 10 20 3600 1000 400 ticked cw=200 cr=3000 rea=50 paused=0 host=claude/claude-sonnet run=export-notes checkpoint=a11ce:2",
    );
    expect(session).toMatchObject({
      run: "export-notes",
      host: "claude",
      model: "claude-sonnet",
      workingSeconds: 3600,
      pausedSeconds: 0,
      input: 1000,
      output: 400,
      cacheWrite: 200,
      cacheRead: 3000,
      reasoning: 50,
    });
    expect(parseSessionLine("a11ce 10 20 - - - ticked paused=off")).toMatchObject({
      workingSeconds: null,
      input: null,
      output: null,
      pausedSeconds: null,
      cacheWrite: null,
    });
  });

  it("decodes a pause reason and keeps a later checkpoint", () => {
    const sessions = dedupeSessions([
      "a11ce 10 20 1 1 1 ticked paused=10 why=usage%20limit checkpoint=same",
      "a11ce 10 20 9 9 9 ticked paused=1200 why=usage%20limit checkpoint=same",
      "not a session",
    ]);
    expect(sessions).toHaveLength(1);
    expect(sessions[0]).toMatchObject({ workingSeconds: 9, input: 9, pausedSeconds: 1200, pauseReason: "usage limit" });
  });

  it("ignores prose outside the session block", () => {
    const text = ["input 99999", "<!-- session-data", line("5"), "-->", "input 99999"].join("\n");
    expect(sessionLinesFromReceipt(text)).toEqual([line("5")]);
  });

  it("counts a session that names two models once", () => {
    const spend = parseSessionLine("a11ce 10 20 10 10 4 ticked host=claude/claude-sonnet+cursor/composer-2.5");
    expect(spend).toBeDefined();
    if (spend === undefined) return;
    const overview = rollUp([
      attribute(spend, { projectId: "p", projectName: "p", run: "one", filed: false, teammate: null }),
    ]);
    expect(overview.total.input).toBe(10);
    expect(overview.byModel).toEqual([
      { model: "claude/claude-sonnet+cursor/composer-2.5", host: null, totals: usageOf(spend) },
    ]);
    expect(overview.byTeammate).toEqual([{ teammate: null, totals: usageOf(spend) }]);
  });

  it("keeps a reported zero and does not turn a missing figure into one", () => {
    const zero = parseSessionLine(line("0"));
    const missing = parseSessionLine("a11ce 10 20 10 - 4 ticked");
    expect(zero).toBeDefined();
    expect(missing).toBeDefined();
    if (zero === undefined || missing === undefined) return;
    const place = { projectId: "p", projectName: "p", run: "one", filed: true, teammate: "mina" };
    const overview = rollUp([attribute(zero, place), attribute(missing, place)]);
    expect(overview.total.input).toBe(0);
    expect(overview.total.cacheWrite).toBeNull();
    expect(overview.byRun).toHaveLength(1);
    expect(overview.byRun[0]?.totals.workingSeconds).toBe(20);
  });

  describe("filtered", () => {
    const place = { projectId: "p", projectName: "p", run: "one", filed: false, teammate: null };
    const session = (started: number, model: string, input: number) => {
      const spend = parseSessionLine(`a11ce ${String(started)} ${String(started + 60)} 60 ${String(input)} 1 ticked host=claude/${model}`);
      if (spend === undefined) throw new Error("the test line did not parse");
      return attribute(spend, place);
    };
    const sessions = [session(1000, "claude-opus", 1), session(2000, "claude-sonnet", 10), session(3000, "claude-opus", 100)];

    it("counts only the sessions that started in the period, ending before its end", () => {
      expect(rollUpFiltered(sessions, { from: 2000, to: 3000 }).total.input).toBe(10);
      expect(rollUpFiltered(sessions, { from: 2000 }).total.input).toBe(110);
      expect(rollUpFiltered(sessions, { to: 2000 }).total.input).toBe(1);
    });

    it("counts only the chosen models, and still lists every model of the period", () => {
      const opus = rollUpFiltered(sessions, { models: ["claude-opus"] });
      expect(opus.total.input).toBe(101);
      expect(opus.byModel.map((model) => model.model)).toEqual(["claude-opus"]);
      expect(opus.models).toEqual(["claude-opus", "claude-sonnet"]);
      expect(rollUpFiltered(sessions, { from: 2500, models: ["claude-opus"] }).models).toEqual(["claude-opus"]);
    });

    it("leaves out a session with no recorded start once a period is set", () => {
      const unplaced = parseSessionLine("a11ce - - 60 5 1 ticked host=claude/claude-opus");
      if (unplaced === undefined) throw new Error("the test line did not parse");
      const all = [...sessions, attribute(unplaced, place)];
      expect(rollUpFiltered(all, {}).total.input).toBe(116);
      expect(rollUpFiltered(all, { from: 0 }).total.input).toBe(111);
    });
  });
});
