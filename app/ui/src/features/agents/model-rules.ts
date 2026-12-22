import type { AgentInfo, AgentModel } from "@contracts/agents";
import { EFFORT_SUPPORT, ORIGINS } from "@contracts/agents";

/** Whether the person added the model or gave it a name, so there is something of theirs to forget. */
export const isWritten = (model: AgentModel): boolean => model.origin === ORIGINS.configured || model.alias !== null;

/** Whether an effort can be given to the agent at all, in a conversation or in a shift. */
export const takesEfforts = ({ capabilities }: AgentInfo): boolean => capabilities.chatEffort !== EFFORT_SUPPORT.none || capabilities.shiftEffort !== EFFORT_SUPPORT.none;
