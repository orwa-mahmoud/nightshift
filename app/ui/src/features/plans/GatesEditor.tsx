import type { Plan } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack, Textarea } from "@mantine/core";
import { useActionClick } from "@shared/catalog/use-action-click";
import { ChangedSince } from "@shared/ui/ChangedSince";
import { StateView } from "@shared/ui/StateView";
import { useUnsaved } from "@shared/ui/use-unsaved";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { PLAN_ACTIONS } from "./action-keys";
import { GATES_HEADING, sectionOf } from "./contract/section";

/** What a command is written between in the plan, so it can hold none. */
const COMMAND_MARK = "`";

/** Writes a plan's gates, one command a line. Gates changed in the meantime show both. */
export const GatesEditor = ({ projectId, plan, onClose }: Readonly<{ projectId: string; plan: Plan; onClose: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const now = { revision: sectionOf(plan, GATES_HEADING).revision, text: plan.gates.join("\n") };
  /** What the form started from: the commands as they were read, and at which revision. */
  const [from, setFrom] = useState(now);
  const [text, setText] = useState(now.text);
  const { setTyped, done, close, question } = useUnsaved(onClose);
  const saving = useActionClick(PLAN_ACTIONS.gates, done);
  const isTyped = text !== from.text;
  useEffect(() => { setTyped(isTyped); }, [setTyped, isTyped]);
  const changedSince = !saving.underway && now.revision !== from.revision;
  const holdsMark = text.includes(COMMAND_MARK);
  const startFromNow = () => { setFrom(now); };
  return (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        saving.send({ projectId, planKey: plan.key, commands: text.split("\n").map((line) => line.trim()).filter((line) => line !== ""), revision: from.revision });
      }}
    >
      <Stack gap="sm" data-testid="plan-gates-editor">
        {changedSince && <ChangedSince now={now.text} onTheirs={() => { startFromNow(); setText(now.text); }} onMine={startFromNow} />}
        <Textarea
          label={t("edit.commands")}
          description={t("edit.hints.commands")}
          error={holdsMark ? t("edit.commandMark", { mark: COMMAND_MARK }) : undefined}
          value={text}
          onChange={(event) => { setText(event.currentTarget.value); }}
          readOnly={saving.pending}
          autosize
          minRows={3}
          maxRows={18}
          autoFocus
          dir="ltr"
          styles={{ input: { fontFamily: "var(--mantine-font-family-monospace)" } }}
        />
        {saving.problem !== null && !changedSince && <StateView state={{ kind: "failed", message: saving.problem }} />}
        <Group justify="flex-end" gap="xs">
          <Button size="xs" variant="default" disabled={saving.pending} onClick={close}>
            {tCommon("actions.cancel")}
          </Button>
          <Button size="xs" type="submit" loading={saving.pending} disabled={changedSince || holdsMark}>
            {tCommon("actions.save")}
          </Button>
        </Group>
      </Stack>
      {question}
    </form>
  );
};
