import { CONTROL_GROUPS, type ControlAgent, type ControlDial, type ControlGroup, type ControlRoom, type ControlShare } from "@contracts/control-room";

/** The groups in the order every dial shows them. */
export const GROUPS: readonly ControlGroup[] = [CONTROL_GROUPS.agent, CONTROL_GROUPS.started, CONTROL_GROUPS.nightshift, CONTROL_GROUPS.other];

export type Measured = keyof ControlShare;

/** What the page is narrowed to: everything, Nightshift's work, or one project by its id. */
export const SCOPES = { all: "all", nightshift: "nightshift" } as const;
export type Scope = string;

export const isInScope = (agent: ControlAgent, scope: Scope): boolean => {
  if (scope === SCOPES.all) return true;
  if (scope === SCOPES.nightshift) return agent.shift !== null;
  return agent.project?.id === scope || agent.shift?.projectId === scope || agent.conversations.some((one) => one.projectId === scope);
};

const sum = (shares: readonly ControlShare[], measured: Measured): number | null => {
  const read = shares.map((share) => share[measured]).filter((figure) => figure !== null);
  // Nothing to add up is nothing used; figures that are all unread are unknown.
  return read.length === 0 && shares.length > 0 ? null : read.reduce((total, figure) => total + figure, 0);
};

/** A dial with only what the scope holds told apart; all the rest is in the last group, so it still adds up. */
export const narrowed = (room: ControlRoom, measured: Measured, scope: Scope): ControlDial => {
  const dial = room[measured];
  if (scope === SCOPES.all || dial.used === null) return dial;
  const processes = room.agents.filter((agent) => isInScope(agent, scope)).flatMap((agent) => agent.processes);
  const of = (group: ControlGroup): number | null => sum(processes.filter((one) => one.group === group), measured);
  const agent = of(CONTROL_GROUPS.agent);
  const started = of(CONTROL_GROUPS.started);
  const nightshift = scope === SCOPES.nightshift ? dial.nightshift : 0;
  return { used: dial.used, agent, started, nightshift, other: Math.max(0, dial.used - (agent ?? 0) - (started ?? 0) - (nightshift ?? 0)) };
};
