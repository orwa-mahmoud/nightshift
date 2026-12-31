import type { Assignment } from "@contracts/plans";
import type { ModelChoice } from "@shared/agents/use-agents";
import { seatOfChoice } from "@shared/agents/seat-choice";
import { SeatSelect } from "./SeatPick";

/** Adds an agent to a list of them: picking its model adds it, and its character and skills are chosen on its own row. */
export const AddAgent = ({ label, choices, disabled, onAdd }: Readonly<{ label: string; choices: readonly ModelChoice[]; disabled: boolean; onAdd: (said: Assignment) => void }>) => (
  <SeatSelect size="xs" w="100%" maw={320} aria-label={label} placeholder={label} choices={choices} value={null} onChange={(value) => { if (value !== null) onAdd(seatOfChoice(value)); }} disabled={disabled} />
);
