import type { ExtraHistoryRules as Extra } from "@contracts/templates";
import { HISTORY_RULES_ACTIONS } from "@contracts/templates";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack, Text, Textarea } from "@mantine/core";
import { Inset } from "@shared/ui/Inset";
import { useFailureText } from "@shared/api/failure";
import { ChangedSince } from "@shared/ui/ChangedSince";
import { PathText } from "@shared/ui/PathText";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useHistoryRulesChange } from "./history-rules";
import { useHeldWords } from "../ui/held-words";

/**
 * The project's extra history rules, in a box of their own: a person adds one without copying the
 * rules they are followed on top of. The box is saved whole, and saving it empty takes them away.
 * What is typed and not saved stays when the saved rules change from another place, which the box then says.
 */
export const ExtraHistoryRules = ({ projectId, extra }: Readonly<{ projectId: string; extra: Extra | null }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const failure = useFailureText();
  const change = useHistoryRulesChange(projectId);
  const saved = (extra?.text ?? "").trimEnd();
  /** What the box holds once something is typed in it; null while it shows the saved rules. */
  const [typed, setTyped] = useState<string | null>(null);
  /** The saved rules that what is typed was written over. */
  const [over, setOver] = useState(saved);
  const changedSince = typed !== null && over !== saved && !change.isPending;
  const wanted = (typed ?? saved).trimEnd();
  useHeldWords(wanted !== saved);
  const save = () => {
    change.mutate(wanted === "" ? { action: HISTORY_RULES_ACTIONS.removeExtra } : { action: HISTORY_RULES_ACTIONS.saveExtra, text: wanted }, {
      onSuccess: () => { setTyped(null); },
    });
  };
  return (
    <Inset data-testid="extra-history-rules">
      <Stack gap="sm">
        <Text size="sm" fw={600}>
          {t("historyRules.extra.title")}
        </Text>
        {extra !== null && <PathText path={extra.named} size="xs" c="dimmed" />}
        <Textarea
          aria-label={t("historyRules.extra.title")}
          description={t("historyRules.extra.hint")}
          placeholder={t("historyRules.extra.example")}
          value={typed ?? saved}
          onChange={(event) => {
            if (typed === null) setOver(saved);
            setTyped(event.currentTarget.value);
          }}
          readOnly={change.isPending}
          autosize
          minRows={2}
          maxRows={14}
          dir="auto"
        />
        {changedSince && <ChangedSince now={saved} onTheirs={() => { setTyped(null); }} onMine={() => { setOver(saved); }} />}
        {change.error !== null && (
          <Text size="xs" c="red" role="alert">
            {failure(change.error)}
          </Text>
        )}
        <Group justify="flex-end">
          <Button size="compact-sm" loading={change.isPending} disabled={wanted === saved || changedSince} onClick={save}>
            {tCommon("actions.save")}
          </Button>
        </Group>
      </Stack>
    </Inset>
  );
};
