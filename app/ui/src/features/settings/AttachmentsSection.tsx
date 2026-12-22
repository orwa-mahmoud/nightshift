import { NAMESPACES } from "@core/constants";
import { BYTES_IN } from "@core/format";
import { Button, Group } from "@mantine/core";
import { useAttachmentSettings, useUpdateSettings } from "@shared/settings/use-settings";
import { Section } from "@shared/ui/Section";
import { useTranslation } from "react-i18next";
import { SettingRow } from "./SettingRow";
import { SaveProblem, SettingNumber } from "./SettingInputs";

/** The unit the limit is written in. */
const MEGABYTE = BYTES_IN.megabyte;

const bytesOf = (megabytes: number): number => Math.round(megabytes * MEGABYTE);

/** Whether a limit can be set: none at all, or one that lets at least a byte through. */
const isLimit = (megabytes: number | null): megabytes is number | null => megabytes === null || bytesOf(megabytes) >= 1;

/**
 * Attachments: the largest file or record a message may carry. With none set, only the agent's own
 * limits apply. The limit saves when the box is left or Enter is pressed, and can be cleared.
 */
export const AttachmentsSection = () => {
  const { t } = useTranslation(NAMESPACES.settings);
  const { maxBytes } = useAttachmentSettings();
  const update = useUpdateSettings();
  const save = (bytes: number | null) => { update.mutate({ attachments: { maxBytes: bytes } }); };
  return (
    <Section title={t("attachments.title")}>
      <SettingRow label={t("attachments.maxBytes.label")} hint={t("attachments.maxBytes.hint")}>
        {(labelId) => (
          <Group gap="xs" wrap="nowrap" align="flex-start">
            <SettingNumber<number | null>
              labelId={labelId}
              value={maxBytes === null ? null : maxBytes / MEGABYTE}
              saving={update.isPending}
              takes={isLimit}
              needs={t("attachments.maxBytes.needs")}
              onSave={(megabytes) => { save(megabytes === null ? null : bytesOf(megabytes)); }}
              placeholder={t("attachments.maxBytes.placeholder")}
              suffix={` ${t("attachments.maxBytes.unit")}`}
              min={0}
              decimalScale={3}
            />
            {maxBytes !== null && (
              <Button variant="subtle" size="xs" onClick={() => { save(null); }} loading={update.isPending}>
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
