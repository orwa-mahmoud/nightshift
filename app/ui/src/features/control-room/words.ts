import { AGENT_DOING, type AgentDoing, type ControlAgent } from "@contracts/control-room";
import { useFigureWords } from "@shared/computer-use/figure-words";
import { createContext, useContext } from "react";
import type { Measured } from "./groups";

/**
 * Whether the processor figures are still to come. Processor use is what was worked between two looks, so the
 * first look at a computer has none, which is not the same as one that cannot be read.
 */
export const AwaitedContext = createContext(false);

/** What stands for a figure that is on its way. */
const AWAITED = "…";

/** Says a figure of memory or processor use, with how it says one that is missing. */
export const useLiveWords = () => {
  const { say } = useFigureWords();
  const isAwaited = useContext(AwaitedContext);
  return {
    isAwaited,
    say: (measured: Measured, value: number | null): string => (value === null && measured === "processor" && isAwaited ? AWAITED : say(measured, value)),
  };
};

/** An open application with no conversation of its own: it is there and takes room, and is no agent at work. */
export const isOnlyOpen = ({ isApplication, conversations, doing }: ControlAgent): boolean => isApplication && conversations.length === 0 && doing === AGENT_DOING.unknown;

/** The word for what an agent does. */
export const stateOf = (agent: ControlAgent): AgentDoing | "open" => (isOnlyOpen(agent) ? "open" : agent.doing);
