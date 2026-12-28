import { toggled } from "@core/lists";
import type { ModelPreferences } from "@contracts/settings";
import { MODEL_ROLES, NO_MODEL_PREFERENCES } from "@contracts/settings";
import { describe, expect, it } from "vitest";
import { agentOf, connectionOf, modelOf } from "../../../test/agents";
import { modelChoiceLabel } from "./use-agents";
import { CHOSEN_FLAGS, flagOf, MODEL_STANDINGS, moved, ordered, pickable, standingOf } from "./model-choices";

const MODELS = ["opus", "sonnet", "haiku", "fable"].map((id) => modelOf(id));
const KEY = "claude/sign-in";
const ids = (models: readonly { id: string }[]) => models.map((model) => model.id);

const preferences = (over: Partial<ModelPreferences>): ModelPreferences => ({ ...NO_MODEL_PREFERENCES, ...over });

describe("the person's choices about models", () => {
  it("names a context window in a short number, also one that is a power of two", () => {
    const named = (contextWindow: number) => modelChoiceLabel(modelOf("pro", { contextWindow }));
    expect([1_000_000, 1_048_576, 272_000].map(named)).toEqual(["pro · 1M", "pro · 1.05M", "pro · 272K"]);
  });

  it("lists a connection's models in the dragged order, the rest after in the agent's own", () => {
    const set = preferences({ connections: { [KEY]: { order: ["fable", "opus"], hidden: [], disabled: [] } } });
    expect(ids(ordered(MODELS, set, KEY))).toEqual(["fable", "opus", "sonnet", "haiku"]);
    expect(ids(ordered(MODELS, NO_MODEL_PREFERENCES, KEY))).toEqual(["opus", "sonnet", "haiku", "fable"]);
    // Another connection's same-named models keep their own order.
    expect(ids(ordered(MODELS, set, "claude/work"))).toEqual(["opus", "sonnet", "haiku", "fable"]);
  });

  it("takes a role's own order, and a project's over both", () => {
    const set = preferences({
      connections: { [KEY]: { order: ["fable"], hidden: [], disabled: [] } },
      roles: { [MODEL_ROLES.reviewer]: { [KEY]: ["haiku", "sonnet"] } },
      projects: { p1: { [KEY]: ["sonnet"] } },
    });
    expect(ids(ordered(MODELS, set, KEY, { role: MODEL_ROLES.builder }))).toEqual(["fable", "opus", "sonnet", "haiku"]);
    expect(ids(ordered(MODELS, set, KEY, { role: MODEL_ROLES.reviewer }))).toEqual(["haiku", "sonnet", "opus", "fable"]);
    expect(ids(ordered(MODELS, set, KEY, { role: MODEL_ROLES.reviewer, projectId: "p1" }))).toEqual(["sonnet", "opus", "haiku", "fable"]);
    expect(ids(ordered(MODELS, set, KEY, { role: MODEL_ROLES.reviewer, projectId: "p2" }))).toEqual(["haiku", "sonnet", "opus", "fable"]);
  });

  it("passes over a model the agent stopped listing, so the list still reads", () => {
    const set = preferences({ connections: { [KEY]: { order: ["gone", "haiku"], hidden: ["gone-too"], disabled: [] } } });
    expect(ids(ordered(MODELS, set, KEY))).toEqual(["haiku", "opus", "sonnet", "fable"]);
    expect(ids(pickable(MODELS, set, KEY))).toEqual(["haiku", "opus", "sonnet", "fable"]);
  });

  it("leaves hidden and disabled models out of a picker, and keeps the one already chosen", () => {
    const set = preferences({ connections: { [KEY]: { order: [], hidden: ["sonnet"], disabled: ["haiku"] } } });
    expect(ids(pickable(MODELS, set, KEY))).toEqual(["opus", "fable"]);
    // A hidden model keeps working where it is chosen; a disabled one stays to be replaced.
    expect(ids(pickable(MODELS, set, KEY, {}, ["sonnet"]))).toEqual(["opus", "sonnet", "fable"]);
    expect(ids(pickable(MODELS, set, KEY, {}, ["haiku", null]))).toEqual(["opus", "haiku", "fable"]);
    expect([standingOf(set, KEY, "sonnet"), standingOf(set, KEY, "haiku"), standingOf(set, KEY, "opus")]).toEqual([MODEL_STANDINGS.hidden, MODEL_STANDINGS.disabled, MODEL_STANDINGS.shown]);
    // Turning either back on brings the model back in its place.
    expect(ids(pickable(MODELS, NO_MODEL_PREFERENCES, KEY))).toEqual(["opus", "sonnet", "haiku", "fable"]);
  });

  it("flags a chosen model that is turned off or that the agent no longer lists, and no other", () => {
    const claude = agentOf("claude", [], { listsModels: true, connections: [connectionOf("sign-in", { models: [modelOf("opus", { fullName: "claude-opus-9" }), modelOf("mine", { origin: "configured" })] }), connectionOf("work", { models: [modelOf("opus")] })] });
    const set = preferences({ connections: { [KEY]: { order: [], hidden: ["opus"], disabled: [] }, "claude/work": { order: [], hidden: [], disabled: ["opus"] } } });
    // Hidden is no flag: the model keeps working where it is chosen.
    expect(flagOf([claude], set, { host: "claude", model: "opus" })).toBeNull();
    // The same model on another connection is its own choice.
    expect(flagOf([claude], set, { host: "claude", connection: "work", model: "opus" })).toBe(CHOSEN_FLAGS.disabled);
    expect(flagOf([claude], set, { host: "claude", model: "mine" })).toBe(CHOSEN_FLAGS.unreported);
    expect(flagOf([claude], set, { host: "claude", model: "retired" })).toBe(CHOSEN_FLAGS.unreported);
    // A model listed by a short name is in good standing by its full name too.
    expect(flagOf([claude], set, { host: "claude", model: "claude-opus-9" })).toBeNull();
    expect(flagOf([claude], set, { host: "claude" })).toBeNull();
    expect(flagOf([claude], set, { host: "codex", model: "gpt" })).toBeNull();
    // An agent that lists no models cannot say one is gone.
    const quiet = agentOf("cursor", [], { listsModels: false, connections: [connectionOf("sign-in", { models: [modelOf("mine", { origin: "configured" })] })] });
    expect(flagOf([quiet], set, { host: "cursor", model: "mine" })).toBeNull();
    // Neither can one that gave no list this time, as a signed-out agent does.
    const signedOut = agentOf("cursor", [], { listsModels: true, connections: [connectionOf("sign-in", { models: [] })] });
    expect(flagOf([signedOut], set, { host: "cursor", model: "grok" })).toBeNull();
  });

  it("moves a model to a place and turns one on or off in a list", () => {
    expect(moved(["a", "b", "c"], "c", 0)).toEqual(["c", "a", "b"]);
    expect(moved(["a", "b", "c"], "a", 2)).toEqual(["b", "c", "a"]);
    expect(moved(["a", "b"], "new", 1)).toEqual(["a", "new", "b"]);
    expect(toggled(["a"], "b", true)).toEqual(["a", "b"]);
    expect(toggled(["a", "b"], "a", false)).toEqual(["b"]);
  });
});
