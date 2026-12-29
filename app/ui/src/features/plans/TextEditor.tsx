import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack, Textarea, TextInput } from "@mantine/core";
import { useActionClick } from "@shared/catalog/use-action-click";
import { StateView } from "@shared/ui/StateView";
import { useUnsaved } from "@shared/ui/use-unsaved";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { ChangedSince } from "@shared/ui/ChangedSince";
import { PLAN_ACTIONS } from "./action-keys";

/** The section of the contract that holds the gates. */
export const GATES_HEADING = "Gates";
/** The section of a plan that lists its items; no section of the contract is called that. */
const ITEMS_HEADING = "Items";
/** A line that opens a section of its own, which the text of another cannot hold. */
const OWN_HEADING = /^##? /m;
/** What a command is written between in the plan, so it can hold none. */
const COMMAND_MARK = "`";

interface Part {
  readonly text: string;
  readonly revision: string;
}

/**
 * Writes one part of a plan's contract as its text: a section, a new one, or with `commands` the
 * gates, one command a line. A part changed in the meantime shows both. What the plan could not hold
 * is said beside its field, before it is sent.
 */
export const TextEditor = ({ projectId, planKey, heading, part, commands, taken = [], onClose }: Readonly<{ projectId: string; planKey: string; heading: string | null; part: Part; commands?: readonly string[] | undefined; /** The headings the contract has already, none of which a new section can take. */ taken?: readonly string[]; onClose: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const gates = commands !== undefined;
  const now = gates ? commands.join("\n") : part.text;
  /** What the form started from: the text as it was read, and at which revision. */
  const [from, setFrom] = useState({ revision: part.revision, text: now });
  const [text, setText] = useState(now);
  const [name, setName] = useState(heading ?? "");
  /** The heading is still being typed, and may go on past the name of another. */
  const [isNaming, setNaming] = useState(false);
  const { setTyped, done, close, question } = useUnsaved(onClose);
  const saving = useActionClick(gates ? PLAN_ACTIONS.gates : PLAN_ACTIONS.section, done);
  const isNew = heading === null;
  const isEmpty = text.trim() === "";
  const isTyped = text !== from.text || (isNew && name.trim() !== "");
  useEffect(() => { setTyped(isTyped); }, [setTyped, isTyped]);
  const changedSince = !isNew && !saving.underway && part.revision !== from.revision;
  const called = [ITEMS_HEADING, ...taken].find((each) => isNew && !saving.underway && each.toLowerCase() === name.trim().toLowerCase());
  const textProblem = (): string | null => {
    if (gates) return text.includes(COMMAND_MARK) ? t("edit.commandMark", { mark: COMMAND_MARK }) : null;
    return OWN_HEADING.test(text) ? t("edit.ownHeading") : null;
  };
  const startFromNow = () => { setFrom({ revision: part.revision, text: now }); };
  const about = (): string | undefined => {
    if (gates) return t("edit.hints.commands");
    return !isNew && isEmpty ? t("edit.hints.emptied") : undefined;
  };
  const problem = textProblem();
  const canSave = !changedSince && called === undefined && problem === null && (!isNew || (name.trim() !== "" && !isEmpty));
  const save = () => {
    const said = gates ? { commands: text.split("\n").map((line) => line.trim()).filter((line) => line !== "") } : { heading: name.trim(), text };
    saving.send({ projectId, planKey, ...said, ...(isNew ? {} : { revision: part.revision }) });
  };
  return (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        save();
      }}
    >
      <Stack gap="sm" data-testid="plan-text-editor">
        {changedSince && <ChangedSince now={now} onTheirs={() => { startFromNow(); setText(now); }} onMine={startFromNow} />}
        {isNew && <TextInput label={t("edit.heading")} value={name} onChange={(event) => { setName(event.currentTarget.value); }} readOnly={saving.pending} onFocus={() => { setNaming(true); }} onBlur={() => { setNaming(false); }} error={called === undefined || isNaming ? undefined : t("edit.headingTaken", { heading: called })} required autoFocus dir="auto" />}
        <Textarea
          label={gates ? t("edit.commands") : t("edit.text")}
          description={about()}
          error={problem}
          required={isNew}
          value={text}
          onChange={(event) => { setText(event.currentTarget.value); }}
          readOnly={saving.pending}
          autosize
          minRows={3}
          maxRows={18}
          autoFocus={!isNew}
          dir={gates ? "ltr" : "auto"}
          styles={gates ? { input: { fontFamily: "var(--mantine-font-family-monospace)" } } : {}}
        />
        {saving.problem !== null && !changedSince && <StateView state={{ kind: "failed", message: saving.problem }} />}
        <Group justify="flex-end" gap="xs">
          <Button size="xs" variant="default" disabled={saving.pending} onClick={close}>
            {tCommon("actions.cancel")}
          </Button>
          <Button size="xs" type="submit" loading={saving.pending} disabled={!canSave}>
            {tCommon("actions.save")}
          </Button>
        </Group>
      </Stack>
      {question}
    </form>
  );
};
