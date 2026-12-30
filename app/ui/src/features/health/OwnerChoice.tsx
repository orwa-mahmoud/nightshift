import type { HealthFinding } from "@contracts/health";
import { NAMESPACES } from "@core/constants";
import { leftToRight } from "@core/direction";
import { fileNameOf } from "@core/path-names";
import { Button, Group, Stack, Text } from "@mantine/core";
import { useLocalStorage } from "@mantine/hooks";
import { WHOLE_TITLE } from "@shared/ui/whole-title";
import { useTranslation } from "react-i18next";

/** Where this browser keeps the findings of a project the person left as they are. */
const leftKey = (projectId: string): string => `nightshift.health.left.${projectId}`;

/** A finding only the person can settle: a button for each shift the record may be of, and leaving it, which moves nothing and can be taken back. */
export const OwnerChoice = ({ projectId, finding, onFix, fixing }: Readonly<{ projectId: string; finding: HealthFinding; onFix: (fix: readonly string[]) => void; fixing: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const [left, setLeft] = useLocalStorage<readonly string[]>({ key: leftKey(projectId), defaultValue: [], getInitialValueInEffect: false });
  if (left.includes(finding.text)) {
    return (
      <Group gap="xs" data-testid="owner-choice-left">
        <Text size="sm" c="dimmed">
          {t("choice.left")}
        </Text>
        <Button size="compact-sm" variant="subtle" onClick={() => { setLeft(left.filter((text) => text !== finding.text)); }}>
          {t("choice.decide")}
        </Button>
      </Group>
    );
  }
  return (
    <Stack gap={6} data-testid="owner-choice">
      <Text size="sm" fw={500}>
        {t("choice.choose")}
      </Text>
      <Group gap="xs" wrap="wrap">
        {finding.choices.map(({ shift, fix }) => (
          <Button key={shift} size="compact-sm" variant="light" styles={WHOLE_TITLE} disabled={fixing} onClick={() => { onFix(fix); }}>
            <bdi>{t("choice.fileWith", { shift: leftToRight(fileNameOf(shift)) })}</bdi>
          </Button>
        ))}
        <Button size="compact-sm" variant="default" disabled={fixing} onClick={() => { setLeft([...left, finding.text]); }}>
          {t("choice.leave")}
        </Button>
      </Group>
    </Stack>
  );
};
