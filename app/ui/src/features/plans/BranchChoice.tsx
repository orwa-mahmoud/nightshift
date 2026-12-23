import type { StartOptions } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Radio, Select, Stack, TextInput } from "@mantine/core";
import { useDebouncedValue } from "@mantine/hooks";
import { useTranslation } from "react-i18next";
import { useBranchProblem } from "./api";

/** Who the branch comes from: the agent names a new one, the project has it, or the person names a new one. */
export const BRANCH_CHOICES = { agent: "agent", there: "there", name: "name" } as const;
type BranchWay = (typeof BRANCH_CHOICES)[keyof typeof BRANCH_CHOICES];
const WAYS: readonly BranchWay[] = Object.values(BRANCH_CHOICES);

/** How a start gets its branch. What each choice was given is kept, so changing one's mind loses nothing. */
export interface BranchDraft {
  readonly choice: BranchWay;
  readonly instruction: string;
  /** The project's branch picked; null until the person picks: the current one stands in the field. */
  readonly there: string | null;
  /** The name of a new branch. */
  readonly name: string;
}

export const FIRST_BRANCH: BranchDraft = { choice: BRANCH_CHOICES.agent, instruction: "", there: null, name: "" };

/** How long after the last key a typed name is checked. */
const CHECK_AFTER_MS = 250;

/** The branch the draft names, empty when it names none yet; null when the agent names it. */
export const branchNamed = (draft: BranchDraft, options: StartOptions): string | null => {
  if (draft.choice === BRANCH_CHOICES.agent) return null;
  return draft.choice === BRANCH_CHOICES.there ? (draft.there ?? options.branch ?? "") : draft.name.trim();
};

/** What a start is asked for: the branch named, or what was said about naming it. */
export const branchArguments = (draft: BranchDraft, options: StartOptions) => {
  const branch = branchNamed(draft, options);
  if (branch !== null) return { branch };
  const instruction = draft.instruction.trim();
  return instruction === "" ? {} : { branchInstruction: instruction };
};

/** What is wrong with the branch chosen, in words; null when a shift can start on it or the agent names it. */
export const useBranchProblemWords = (projectId: string, draft: BranchDraft, options: StartOptions | undefined): string | null => {
  const { t } = useTranslation(NAMESPACES.plans);
  const typed = options === undefined ? null : branchNamed(draft, options);
  const [settled] = useDebouncedValue(typed, CHECK_AFTER_MS);
  const check = useBranchProblem(projectId, settled);
  if (typed === null) return null;
  if (typed === "") return t(draft.choice === BRANCH_CHOICES.there ? "start.branch.noneChosen" : "start.branch.empty");
  const kind = settled === typed ? check.data?.problem?.kind : undefined;
  return kind === undefined ? null : t(`start.branch.problems.${kind}`);
};

/**
 * The branch a shift works on: a new one the agent names, from the plan and what the person says about
 * it, one the project has, picked from the list of those that are free, or a new one the person names.
 * A name Git would not take is said beside the field, and so is one the project has already.
 */
export const BranchChoice = ({ options, draft, problem, onChange }: Readonly<{ options: StartOptions; draft: BranchDraft; problem: string | null; onChange: (draft: BranchDraft) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  return (
    <Radio.Group
      label={t("start.branch.label")}
      value={draft.choice}
      onChange={(value) => { onChange({ ...draft, choice: WAYS.find((way) => way === value) ?? BRANCH_CHOICES.agent }); }}
      data-testid="branch-choice"
    >
      <Stack gap="xs" mt={6}>
        <Radio size="sm" value={BRANCH_CHOICES.agent} label={t("start.branch.agent")} description={t("start.branch.agentSays")} />
        {draft.choice === BRANCH_CHOICES.agent && (
          <TextInput ms={30} size="sm" label={t("start.branch.instruction")} placeholder={t("start.branch.instructionExample")} value={draft.instruction} dir="auto" onChange={(event) => { onChange({ ...draft, instruction: event.currentTarget.value }); }} />
        )}
        <Radio size="sm" value={BRANCH_CHOICES.there} label={t("start.branch.there")} description={t(options.branches.length === 0 ? "start.branch.noneFree" : "start.branch.thereSays")} disabled={options.branches.length === 0} />
        {draft.choice === BRANCH_CHOICES.there && (
          <Select
            ms={30}
            size="sm"
            label={t("start.branch.thereField")}
            placeholder={t("start.branch.therePick")}
            data={[...options.branches]}
            nothingFoundMessage={t("start.branch.noneFound")}
            value={branchNamed(draft, options)}
            error={problem}
            onChange={(there) => { onChange({ ...draft, there }); }}
            searchable
            allowDeselect={false}
            dir="ltr"
          />
        )}
        <Radio size="sm" value={BRANCH_CHOICES.name} label={t("start.branch.name")} description={t("start.branch.nameSays")} />
        {draft.choice === BRANCH_CHOICES.name && (
          <TextInput
            ms={30}
            size="sm"
            label={t("start.branch.field")}
            description={options.branches.includes(draft.name.trim()) ? t("start.branch.known") : undefined}
            inputWrapperOrder={["label", "input", "description", "error"]}
            value={draft.name}
            error={problem}
            onChange={(event) => { onChange({ ...draft, name: event.currentTarget.value }); }}
            dir="ltr"
          />
        )}
      </Stack>
    </Radio.Group>
  );
};
