import type { AgentInfo } from "@contracts/agents";
import { shortNameOf } from "@core/short-name";

/** `base`, or with the first number from 2 on that makes it a word nothing has yet. */
export const freeOf = (base: string, separator: string, isTaken: (word: string) => boolean): string => {
  let word = base;
  let count = 1;
  while (isTaken(word)) {
    count += 1;
    word = `${base}${separator}${String(count)}`;
  }
  return word;
};

/** The short name a new connection takes from its name, one the agent has none of; a name in another script gives `plain`. */
export const idFor = (agent: AgentInfo, label: string, plain: string): string => {
  const short = shortNameOf(label);
  return freeOf(short === "" ? plain : short, "-", (id) => agent.connections.some((each) => each.id === id));
};
