import { APPROVAL_POLICIES, type ApprovalPolicy } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { Radio, Stack } from "@mantine/core";
import { useUpdateSettings } from "@shared/settings/use-settings";
import { Section } from "@shared/ui/Section";
import { useTranslation } from "react-i18next";
import { SaveProblem } from "./SettingInputs";
import { SettingRow } from "./SettingRow";

const CHOICES = Object.values(APPROVAL_POLICIES);

/** Which of an agent's changes the person is asked about first. Nothing an agent calls changes it. */
export const AskBeforeSection = ({ askBefore }: Readonly<{ askBefore: ApprovalPolicy }>) => {
  const { t } = useTranslation(NAMESPACES.settings);
  const update = useUpdateSettings();
  return (
    <Section title={t("askBefore.title")}>
      <SettingRow label={t("askBefore.label")} hint={t("askBefore.hint")} alignTop>
        {(labelId) => (
          <Radio.Group
            aria-labelledby={labelId}
            value={askBefore}
            onChange={(value) => {
              const chosen = CHOICES.find((choice) => choice === value);
              if (chosen !== undefined) update.mutate({ askBefore: chosen });
            }}
          >
            <Stack gap="xs">
              {CHOICES.map((choice) => <Radio key={choice} value={choice} label={t(`askBefore.${choice}`)} />)}
            </Stack>
          </Radio.Group>
        )}
      </SettingRow>
      <SaveProblem error={update.error} />
    </Section>
  );
};
