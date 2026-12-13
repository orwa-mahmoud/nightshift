import type { ChatSettings } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { NumberInput } from "@mantine/core";
import { ApiError } from "@shared/api/client";
import { useChatSettings, useUpdateSettings } from "@shared/settings/use-settings";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { SettingRow } from "./SettingRow";

/** One whole-number chat setting: it saves when the box is left or Enter is pressed, and 0 sets no limit. */
const ChatNumber = ({ field, suffix }: Readonly<{ field: keyof ChatSettings; suffix: string }>) => {
  const { t } = useTranslation(NAMESPACES.settings);
  const current = useChatSettings()[field];
  const update = useUpdateSettings();
  const [value, setValue] = useState<number | string>(current);
  useEffect(() => { setValue(current); }, [current]);
  const save = () => {
    const next = Number(value);
    if (value === "" || !Number.isInteger(next) || next < 0) {
      setValue(current);
      return;
    }
    if (next !== current) update.mutate({ chat: { [field]: next } });
  };
  return (
    <SettingRow label={t(`chat.${field}.label`)} hint={t(`chat.${field}.hint`)}>
      {(labelId) => (
        <NumberInput
          aria-labelledby={labelId}
          value={value}
          onChange={setValue}
          onBlur={save}
          onKeyDown={(event) => { if (event.key === "Enter") save(); }}
          suffix={` ${suffix}`}
          min={0}
          allowDecimal={false}
          w={160}
        />
      )}
    </SettingRow>
  );
};

/**
 * Conversations: how long an idle agent keeps its process, and how much of an earlier conversation
 * an agent that joins it is handed. Both are defaults; 0 sets no limit.
 */
export const ChatSection = () => {
  const { t } = useTranslation(NAMESPACES.settings);
  const { t: tCommon } = useTranslation();
  const update = useUpdateSettings();
  return (
    <Section title={t("chat.title")}>
      <ChatNumber field="idleStopMinutes" suffix={t("chat.idleStopMinutes.unit")} />
      <ChatNumber field="handoffChars" suffix={t("chat.handoffChars.unit")} />
      {update.error !== null && <StateView state={{ kind: "failed", message: tCommon(`errors.${update.error instanceof ApiError ? update.error.code : "internal"}`) }} />}
    </Section>
  );
};
