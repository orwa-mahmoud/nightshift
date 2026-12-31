import type { ShiftSummary } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Stack, Text } from "@mantine/core";
import { plainWords } from "@shared/markdown/parse";
import { owesEvidence } from "@shared/shifts/standing";
import { Folded } from "@shared/ui/Folded";
import { Section } from "@shared/ui/Section";
import { useTranslation } from "react-i18next";

/** Which items of a finished shift lack the evidence its plan asks for, and what can be done about it. */
export const LackingEvidence = ({ shift }: Readonly<{ shift: ShiftSummary }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  return (
    <Stack gap="xs" data-testid="evidence-missing">
      <Text size="sm">{t("evidenceMissing.items")}</Text>
      <Stack gap={4}>
        <Folded items={shift.evidenceMissing ?? []}>
          {(item) => (
            <Text key={item} size="sm">
              <bdi>{plainWords(item)}</bdi>
            </Text>
          )}
        </Folded>
      </Stack>
      <Text size="sm" c="dimmed">
        {t(owesEvidence(shift) ? "evidenceMissing.resume" : "evidenceMissing.archive")}
      </Text>
    </Stack>
  );
};

/** A shift that ended for good without all of its evidence. Nothing for any other shift: one that can still add it says so where it is resumed. */
export const EvidenceMissing = ({ shift }: Readonly<{ shift: ShiftSummary }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  if (shift.evidenceMissing === undefined || owesEvidence(shift)) return null;
  return (
    <Section title={t("evidenceMissing.title")}>
      <LackingEvidence shift={shift} />
    </Section>
  );
};
