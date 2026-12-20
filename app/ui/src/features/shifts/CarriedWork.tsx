import type { CarriedKind, CarriedRecord } from "@contracts/shifts";
import { CARRIED_KINDS } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Anchor, Badge, Group, Stack, Text } from "@mantine/core";
import { InlineText } from "@shared/markdown/InlineText";
import { projectTabPath, type ProjectTab } from "@shared/project-tabs";
import { Section } from "@shared/ui/Section";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

/** The project's list that holds each kind of carried record. */
const PLACES: Readonly<Record<CarriedKind, ProjectTab>> = {
  [CARRIED_KINDS.item]: "drafts",
  [CARRIED_KINDS.decision]: "decisions",
  [CARRIED_KINDS.snag]: "findings",
};

/** Where each piece of work a filed shift left open went; nothing for a shift that left none. */
export const CarriedWork = ({ projectId, carried }: Readonly<{ projectId: string; carried: readonly CarriedRecord[] }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { t: tCommon } = useTranslation();
  if (carried.length === 0) return null;
  return (
    <Section title={t("carried.title")}>
      <Stack gap="sm" data-testid="carried-work">
        <Text size="sm" c="dimmed">
          {t("carried.about")}
        </Text>
        {carried.map((record) => (
          <Stack key={`${record.kind} ${record.path} ${record.title}`} gap={4} data-testid="carried-record" data-kind={record.kind}>
            <Group gap="xs">
              <Badge size="sm" variant="light" color="gray" tt="none">
                {t(`carried.kinds.${record.kind}`)}
              </Badge>
              <Anchor component={Link} to={projectTabPath(projectId, PLACES[record.kind])} size="xs" title={record.path}>
                {t("carried.openIn", { place: tCommon(`project.tabs.${PLACES[record.kind]}`) })}
              </Anchor>
            </Group>
            <Text size="sm" style={{ overflowWrap: "anywhere" }}>
              <InlineText text={record.title} />
            </Text>
          </Stack>
        ))}
      </Stack>
    </Section>
  );
};
