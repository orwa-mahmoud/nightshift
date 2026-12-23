import type { ModelChoices, ModelPreferences, ModelPreferencesPatch, ModelRole } from "@contracts/settings";
import type { PickContext } from "@shared/agents/model-choices";

/** Whose order of models a change is about: every picker's, one role's, or one project's. */
export type Scope = { readonly kind: "all" } | { readonly kind: "role"; readonly role: ModelRole } | { readonly kind: "project"; readonly projectId: string };

/** The picker a scope orders models for: one role's, one project's, or every picker's. */
export const contextOf = (scope: Scope): PickContext => {
  if (scope.kind === "role") return { role: scope.role };
  if (scope.kind === "project") return { projectId: scope.projectId };
  return {};
};

/** The change that sets, or with null forgets, a connection's order in one scope. */
export const orderPatch = (scope: Scope, key: string, order: readonly string[] | null): ModelPreferencesPatch => {
  if (scope.kind === "role") return { roles: { [scope.role]: { [key]: order } } };
  if (scope.kind === "project") return { projects: { [scope.projectId]: { [key]: order } } };
  return { connections: { [key]: { order: order ?? [] } } };
};

const NO_CHOICES: ModelChoices = { order: [], hidden: [], disabled: [] };

/** What the person chose about one connection's models, for every picker. */
export const choicesOf = (preferences: ModelPreferences, key: string): ModelChoices => preferences.connections[key] ?? NO_CHOICES;
