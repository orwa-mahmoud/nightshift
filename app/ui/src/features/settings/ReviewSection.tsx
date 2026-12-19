import { DEFAULT_COMMENT_KINDS, type DefaultCommentKind } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { Select } from "@mantine/core";
import { useUpdateSettings } from "@shared/settings/use-settings";
import { Section } from "@shared/ui/Section";
import { useTranslation } from "react-i18next";
import { SaveProblem } from "./SettingInputs";
import { SettingRow } from "./SettingRow";

/** Reviewing a shift's work: what a new comment on a receipt starts as. */
export const ReviewSection = ({ commentKind }: Readonly<{ commentKind: DefaultCommentKind }>) => {
  const { t } = useTranslation(NAMESPACES.settings);
  const update = useUpdateSettings();
  return (
    <Section title={t("review.title")}>
      <SettingRow label={t("review.commentKind.label")} hint={t("review.commentKind.hint")}>
        {(labelId) => (
          <Select
            aria-labelledby={labelId}
            value={commentKind}
            onChange={(value) => {
              const kind = Object.values(DEFAULT_COMMENT_KINDS).find((candidate) => candidate === value);
              if (kind !== undefined) update.mutate({ commentKind: kind });
            }}
            allowDeselect={false}
            data={Object.values(DEFAULT_COMMENT_KINDS).map((value) => ({ value, label: t(`review.commentKind.${value}`) }))}
          />
        )}
      </SettingRow>
      <SaveProblem error={update.error} />
    </Section>
  );
};
