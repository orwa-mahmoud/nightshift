import type { AgentModel } from "@contracts/agents";

/** The model that goes by `name` among those an agent lists: the one with that id, else the one with that full name. */
export const modelNamed = (models: readonly AgentModel[], name: string | undefined): AgentModel | undefined =>
  name === undefined ? undefined : (models.find((model) => model.id === name) ?? models.find((model) => model.fullName === name));
