import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack, Textarea, TextInput } from "@mantine/core";
import { useActionClick } from "@shared/catalog/use-action-click";
import { StateView } from "@shared/ui/StateView";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { ChangedSince } from "./ChangedSince";
import { PLAN_ACTIONS } from "./PlanActions";

/** The section of the contract that holds the gates. */
export const GATES_HEADING = "Gates";

interface Part {
  readonly text: string;
  readonly revision: string;
}

/**
 * Writes one part of a plan's contract as its text: a section, a new one, or with `commands` the
 * gates, one command a line. A part changed in the meantime shows both.
 */
export const TextEditor = ({ projectId, planKey, heading, part, commands, onClose }: Readonly<{ projectId: string; planKey: string; heading: string | null; part: Part; commands?: readonly string[] | undefined; onClose: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const gates = commands !== undefined;
  const now = gates ? commands.join("\n") : part.text;
  const [from, setFrom] = useState(part.revision);
  const [text, setText] = useState(now);
  const [name, setName] = useState(heading ?? "");
  const saving = useActionClick(gates ? PLAN_ACTIONS.gates : PLAN_ACTIONS.section, onClose);
  const changedSince = heading !== null && part.revision !== from;
  const save = () => {
    const said = gates ? { commands: text.split("\n").map((line) => line.trim()).filter((line) => line !== "") } : { heading: name.trim(), text };
    saving.send({ projectId, planKey, ...said, ...(heading === null ? {} : { revision: part.revision }) });
  };
  return (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        save();
      }}
    >
      <Stack gap="sm" data-testid="plan-text-editor">
        {changedSince && <ChangedSince now={now} onTheirs={() => { setFrom(part.revision); setText(now); }} onMine={() => { setFrom(part.revision); }} />}
        {heading === null && <TextInput label={t("edit.heading")} value={name} onChange={(event) => { setName(event.currentTarget.value); }} required autoFocus dir="auto" />}
        <Textarea
          label={gates ? t("edit.commands") : t("edit.text")}
          description={gates ? t("edit.hints.commands") : undefined}
          value={text}
          onChange={(event) => { setText(event.currentTarget.value); }}
          autosize
          minRows={3}
          maxRows={18}
          autoFocus={heading !== null}
          dir={gates ? "ltr" : "auto"}
          styles={gates ? { input: { fontFamily: "var(--mantine-font-family-monospace)" } } : {}}
        />
        {saving.problem !== null && !changedSince && <StateView state={{ kind: "failed", message: saving.problem }} />}
        <Group justify="flex-end" gap="xs">
          <Button size="xs" variant="default" disabled={saving.pending} onClick={onClose}>
            {tCommon("actions.cancel")}
          </Button>
          <Button size="xs" type="submit" loading={saving.pending} disabled={changedSince || name.trim() === ""}>
            {tCommon("actions.save")}
          </Button>
        </Group>
      </Stack>
    </form>
  );
};
