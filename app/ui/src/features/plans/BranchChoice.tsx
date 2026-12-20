import type { StartOptions } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Autocomplete, Radio, Stack, TextInput } from "@mantine/core";
import { useDebouncedValue } from "@mantine/hooks";
import { useTranslation } from "react-i18next";
import { useBranchProblem } from "./api";

export const BRANCH_CHOICES = { agent: "agent", name: "name" } as const;

/** How a start names its branch. Both texts are kept, so changing one's mind loses nothing. */
export interface BranchDraft {
  readonly choice: (typeof BRANCH_CHOICES)[keyof typeof BRANCH_CHOICES];
  readonly instruction: string;
  /** Null until the person types: the project's current branch stands in the field. */
  readonly name: string | null;
}

export const FIRST_BRANCH: BranchDraft = { choice: BRANCH_CHOICES.agent, instruction: "", name: null };

/** How long after the last key a typed name is checked. */
const CHECK_AFTER_MS = 250;

const nameIn = (draft: BranchDraft, options: StartOptions): string => (draft.name ?? options.branch ?? "").trim();

/** What a start is asked for: the name as typed, or what was said about naming it. */
export const branchArguments = (draft: BranchDraft, options: StartOptions) => {
  if (draft.choice === BRANCH_CHOICES.name) return { branch: nameIn(draft, options) };
  const instruction = draft.instruction.trim();
  return instruction === "" ? {} : { branchInstruction: instruction };
};

/** What is wrong with the name chosen, in words; null when a shift can start on it or the agent names it. */
export const useBranchProblemWords = (projectId: string, draft: BranchDraft, options: StartOptions | undefined): string | null => {
  const { t } = useTranslation(NAMESPACES.plans);
  const typed = draft.choice === BRANCH_CHOICES.name && options !== undefined ? nameIn(draft, options) : null;
  const [settled] = useDebouncedValue(typed, CHECK_AFTER_MS);
  const check = useBranchProblem(projectId, settled);
  if (typed === null) return null;
  if (typed === "") return t("start.branch.empty");
  const kind = settled === typed ? check.data?.problem?.kind : undefined;
  return kind === undefined ? null : t(`start.branch.problems.${kind}`);
};

/**
 * Who names the branch a shift works on: the agent, from the plan and what the person says about it,
 * or the person, with a new name or one the project has. A name Git would not take is said beside
 * the field.
 */
export const BranchChoice = ({ options, draft, problem, onChange }: Readonly<{ options: StartOptions; draft: BranchDraft; problem: string | null; onChange: (draft: BranchDraft) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  return (
    <Radio.Group
      label={t("start.branch.label")}
      value={draft.choice}
      onChange={(value) => { onChange({ ...draft, choice: value === BRANCH_CHOICES.name ? BRANCH_CHOICES.name : BRANCH_CHOICES.agent }); }}
      data-testid="branch-choice"
    >
      <Stack gap="xs" mt={6}>
        <Radio size="sm" value={BRANCH_CHOICES.agent} label={t("start.branch.agent")} description={t("start.branch.agentSays")} />
        {draft.choice === BRANCH_CHOICES.agent && (
          <TextInput ms={30} size="sm" label={t("start.branch.instruction")} placeholder={t("start.branch.instructionExample")} value={draft.instruction} dir="auto" onChange={(event) => { onChange({ ...draft, instruction: event.currentTarget.value }); }} />
        )}
        <Radio size="sm" value={BRANCH_CHOICES.name} label={t("start.branch.name")} description={t("start.branch.nameSays")} />
        {draft.choice === BRANCH_CHOICES.name && (
          <Autocomplete ms={30} size="sm" label={t("start.branch.field")} data={[...options.branches]} value={draft.name ?? options.branch ?? ""} error={problem} onChange={(name) => { onChange({ ...draft, name }); }} comboboxProps={{ withinPortal: false }} />
        )}
      </Stack>
    </Radio.Group>
  );
};
