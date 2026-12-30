import { NAMESPACES } from "@core/constants";
import { Anchor, Button, Group, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { InlineText } from "@shared/markdown/InlineText";
import { projectShiftPath } from "@shared/project-tabs";
import { CardTitle } from "@shared/table/CardTitle";
import { IconBug, IconCheck, IconClockPause } from "@tabler/icons-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { plainWords } from "@shared/markdown/parse";
import type { ProjectFinding } from "./api";

/** Where a finding was made: its shift, linked, and the item it names, after its project where the list has several. */
export const FindingPlace = ({ finding, showProject = false }: Readonly<{ finding: ProjectFinding; showProject?: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.findings);
  return (
    <Text size="xs" c="dimmed" component="div" style={{ position: "relative", zIndex: 1 }}>
      {showProject && <><bdi>{finding.projectName}</bdi>{" · "}</>}
      {finding.shiftId === null ? (
        t("project")
      ) : (
        <Anchor component={Link} to={projectShiftPath(finding.projectId, finding.shiftId)} size="xs" onClick={(event) => { event.stopPropagation(); }}>
          {finding.shift}
        </Anchor>
      )}
      {finding.item !== null && <bdi>{` · ${plainWords(finding.item.title)}`}</bdi>}
    </Text>
  );
};

interface ButtonsProps {
  /** Whether this one is being kept for later now. */
  readonly keeping: boolean;
  /** Whether any is, so no other can be. */
  readonly blocked: boolean;
  readonly onClose: () => void;
  readonly onKeep: () => void;
}

/** What a person does with one finding: close it, or keep it for a later shift. */
export const FindingButtons = ({ keeping, blocked, onClose, onKeep }: ButtonsProps) => {
  const { t } = useTranslation(NAMESPACES.findings);
  return (
    <Group gap={6} wrap="nowrap" onClick={(event) => { event.stopPropagation(); }}>
      <Button size="xs" variant="light" color="teal" leftSection={<IconCheck size={14} />} onClick={onClose}>
        {t("actions.close")}
      </Button>
      <Button size="xs" variant="light" leftSection={<IconClockPause size={14} />} loading={keeping} disabled={blocked} onClick={onKeep}>
        {t("actions.keep")}
      </Button>
    </Group>
  );
};

/** One finding as a card: what was found, the evidence, where and when. */
export const FindingCard = ({ finding, showProject, pick, actions }: Readonly<{ finding: ProjectFinding; showProject: boolean; pick: ReactNode; actions: ReactNode }>) => {
  const { t } = useTranslation(NAMESPACES.findings);
  const format = useFormat();
  return (
    <Stack gap="xs" data-testid="finding-card">
      <Group gap={8} wrap="nowrap" align="flex-start">
        <IconBug size={18} color="var(--mantine-color-orange-6)" style={{ flex: "none", marginTop: 2 }} />
        <CardTitle fw={600} lineClamp={4} style={{ flex: 1, minWidth: 0 }}>
          <InlineText text={finding.title} />
        </CardTitle>
        {pick}
      </Group>
      {finding.evidence !== "" && (
        <Text size="sm" c="dimmed" lineClamp={3}>
          <InlineText text={finding.evidence} />
        </Text>
      )}
      <FindingPlace finding={finding} showProject={showProject} />
      {finding.day !== "" && (
        <Text size="xs" c="dimmed">
          {t("found", { when: format.calendarDate(finding.day) })}
        </Text>
      )}
      {actions}
    </Stack>
  );
};
