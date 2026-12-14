import { NAMESPACES } from "@core/constants";
import { BYTES_IN } from "@core/format";
import { Button, Group } from "@mantine/core";
import { useAttachmentSettings, useUpdateSettings } from "@shared/settings/use-settings";
import { Section } from "@shared/ui/Section";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { SettingRow } from "./SettingRow";
import { SaveProblem, SavingNumberInput } from "./SettingInputs";

/** The unit the limit is written in. */
const MEGABYTE = BYTES_IN.megabyte;

/** The limit in megabytes, as the box shows it; empty when none is set. */
const shown = (maxBytes: number | null): number | string => (maxBytes === null ? "" : maxBytes / MEGABYTE);

/**
 * Attachments: the largest file or record a message may carry. With none set, only the agent's own
 * limits apply. The limit saves when the box is left or Enter is pressed, and can be cleared.
 */
export const AttachmentsSection = () => {
  const { t } = useTranslation(NAMESPACES.settings);
  const { maxBytes } = useAttachmentSettings();
  const update = useUpdateSettings();
  const [value, setValue] = useState<number | string>(shown(maxBytes));
  useEffect(() => { setValue(shown(maxBytes)); }, [maxBytes]);
  const save = () => {
    if (value === "") {
      if (maxBytes !== null) update.mutate({ attachments: { maxBytes: null } });
      return;
    }
    const bytes = Math.round(Number(value) * MEGABYTE);
    if (!Number.isFinite(bytes) || bytes < 1) {
      setValue(shown(maxBytes));
      return;
    }
    if (bytes !== maxBytes) update.mutate({ attachments: { maxBytes: bytes } });
  };
  return (
    <Section title={t("attachments.title")}>
      <SettingRow label={t("attachments.maxBytes.label")} hint={t("attachments.maxBytes.hint")}>
        {(labelId) => (
          <Group gap="xs" wrap="nowrap">
            <SavingNumberInput
              aria-labelledby={labelId}
              value={value}
              onChange={setValue}
              onSave={save}
              placeholder={t("attachments.maxBytes.placeholder")}
              suffix={` ${t("attachments.maxBytes.unit")}`}
              min={0}
              decimalScale={3}
              w={140}
            />
            {maxBytes !== null && (
              <Button variant="subtle" size="xs" onClick={() => { update.mutate({ attachments: { maxBytes: null } }); }} loading={update.isPending}>
                {t("attachments.maxBytes.clear")}
              </Button>
            )}
          </Group>
        )}
      </SettingRow>
      <SaveProblem error={update.error} />
    </Section>
  );
};
