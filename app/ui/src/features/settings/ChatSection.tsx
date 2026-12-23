import type { ChatSettings } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { isWholeWithin } from "@shared/hooks/use-saved-number";
import { useChatSettings, useUpdateSettings } from "@shared/settings/use-settings";
import { Section } from "@shared/ui/Section";
import { useTranslation } from "react-i18next";
import { SaveProblem, SettingNumber } from "./SettingInputs";
import { SettingRow } from "./SettingRow";

/**
 * Conversations: how long an idle agent keeps its process, and how much of an earlier conversation
 * an agent that joins it is handed. Both are defaults; 0 sets no limit.
 */
export const ChatSection = () => {
  const { t } = useTranslation(NAMESPACES.settings);
  const chat = useChatSettings();
  const update = useUpdateSettings();
  const row = (field: keyof ChatSettings, unit: string) => (
    <SettingRow label={t(`chat.${field}.label`)} hint={t(`chat.${field}.hint`)}>
      {(labelId) => (
        <SettingNumber
          labelId={labelId}
          value={chat[field]}
          saving={update.isPending}
          takes={isWholeWithin(0)}
          needs={t("chat.needs")}
          onSave={(value) => { update.mutate({ chat: { [field]: value } }); }}
          suffix={` ${unit}`}
          min={0}
          allowDecimal={false}
        />
      )}
    </SettingRow>
  );
  return (
    <Section title={t("chat.title")}>
      {row("idleStopMinutes", t("chat.idleStopMinutes.unit"))}
      {row("handoffChars", t("chat.handoffChars.unit"))}
      <SaveProblem error={update.error} />
    </Section>
  );
};
