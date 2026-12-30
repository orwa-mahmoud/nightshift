import type { RuleSetting, RuleSettingsResponse } from "@contracts/plans";

/** A switch that is on as Nightshift ships it, for a test to make the setting it is about. */
export const ruleSetting = (name: string, over: Partial<RuleSetting> = {}): RuleSetting => ({
  name,
  kind: "switch",
  choices: [],
  open: false,
  ordered: false,
  path: null,
  pathFrom: null,
  fields: [],
  minimum: null,
  nullable: false,
  description: "",
  value: true,
  source: "built-in",
  from: null,
  project: null,
  builtIn: true,
  differs: false,
  adds: null,
  changeable: true,
  needs: [],
  counts: true,
  ...over,
});

/** What the server answers for a place with these settings; every one is among the first unless `over` names others. */
export const settingsAnswer = (settings: readonly RuleSetting[], over: Partial<RuleSettingsResponse> = {}): RuleSettingsResponse => ({ settings, first: settings.map(({ name }) => name), ended: false, hostsWithoutToolSelection: [], ...over });
