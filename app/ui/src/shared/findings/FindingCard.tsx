import { NAMESPACES } from "@core/constants";
import { Anchor, Badge, Button, Group, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import type { BlockContext } from "@shared/markdown/Blocks";
import { Blocks } from "@shared/markdown/Blocks";
import { InlineText } from "@shared/markdown/InlineText";
import { parseBlocks, plainWords } from "@shared/markdown/parse";
import { projectShiftPath } from "@shared/project-tabs";
import { CardTitle } from "@shared/table/CardTitle";
import { DialogFooter } from "@shared/ui/DialogFooter";
import { IconBug, IconCheck, IconClockPause } from "@tabler/icons-react";
import { memo, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import type { ProjectFinding } from "./api";
import { FINDING_COLOURS, findingState } from "./state";

/** What a finding's card and its window say of it, on a shift's page and on a project's alike. */
export interface FindingFacts {
  readonly title: string;
  /** What was seen, as Markdown. */
  readonly evidence: string;
  /** How it was settled, as its record writes it; null while it is open. */
  readonly disposition: string | null;
  /** The day it was found, as `YYYY-MM-DD`; empty when its record gives none. */
  readonly day: string;
}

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
  readonly onClose: () => void;
  readonly onKeep: () => void;
}

/** What a person does with one finding: close it, or keep it for a later shift. */
export const FindingButtons = ({ keeping, onClose, onKeep }: ButtonsProps) => {
  const { t } = useTranslation(NAMESPACES.findings);
  return (
    <Group gap={6} wrap="nowrap" onClick={(event) => { event.stopPropagation(); }}>
      <Button size="xs" variant="light" color="teal" leftSection={<IconCheck size={14} />} onClick={onClose}>
        {t("actions.close")}
      </Button>
      <Button size="xs" variant="light" leftSection={<IconClockPause size={14} />} loading={keeping} onClick={onKeep}>
        {t("actions.keep")}
      </Button>
    </Group>
  );
};

/** The state a finding stands in, as a badge. */
export const FindingStateBadge = ({ disposition }: Readonly<Pick<FindingFacts, "disposition">>) => {
  const { t } = useTranslation(NAMESPACES.findings);
  const state = findingState(disposition);
  return (
    <Badge color={FINDING_COLOURS[state]} style={{ flex: "none" }} data-testid="finding-state">
      {t(state === "open" || state === "settled" ? `state.${state}` : `disposition.${state}`)}
    </Badge>
  );
};

/** One finding as a card, wherever findings are listed: its title and state, what was seen, where and when, and what was done. */
export const FindingCard = memo(function FindingCard({ finding, place, pick, actions }: Readonly<{ finding: FindingFacts; /** Where it was made, in the words of the list it is in. */ place?: ReactNode; /** The box that chooses it, in a list whose findings are chosen. */ pick?: ReactNode; actions?: ReactNode }>) {
  const { t } = useTranslation(NAMESPACES.findings);
  const format = useFormat();
  const { title, evidence, disposition, day } = finding;
  return (
    <Stack gap="xs" data-testid="finding-card">
      <Group gap={8} wrap="nowrap" align="flex-start">
        <IconBug size={18} color="var(--mantine-color-orange-6)" style={{ flex: "none", marginTop: 2 }} />
        <CardTitle fw={600} lineClamp={4} style={{ flex: 1, minWidth: 0 }}>
          <InlineText text={title} />
        </CardTitle>
        <FindingStateBadge disposition={disposition} />
        {pick}
      </Group>
      {evidence !== "" && (
        <Text size="sm" c="dimmed" lineClamp={3}>
          <InlineText text={evidence} />
        </Text>
      )}
      {place}
      {day !== "" && (
        <Text size="xs" c="dimmed">
          {t("found", { when: format.calendarDate(day) })}
        </Text>
      )}
      {disposition !== null && (
        <Text size="sm" lineClamp={2} data-testid="finding-done">
          <InlineText text={disposition} />
        </Text>
      )}
      {actions}
    </Stack>
  );
});

/** A part of an open finding under its name. */
const Part = ({ label, children }: Readonly<{ label: string; children: ReactNode }>) => (
  <Stack gap={4}>
    <Text component="h3" size="sm" c="dimmed" fw={600} m={0}>
      {label}
    </Text>
    {children}
  </Stack>
);

/** An open finding: its state, where and when it was found, what was seen and what was done, then its actions. The window it is in shows its title. */
export const FindingView = ({ finding, place, links, actions }: Readonly<{ finding: FindingFacts; place?: ReactNode; links: BlockContext; actions?: ReactNode }>) => {
  const { t } = useTranslation(NAMESPACES.findings);
  const format = useFormat();
  const { evidence, disposition, day } = finding;
  return (
    <Stack gap="md" data-testid="finding-view">
      <Stack gap={6}>
        <Group gap="xs">
          <FindingStateBadge disposition={disposition} />
          {day !== "" && <Text size="xs" c="dimmed">{t("found", { when: format.calendarDate(day) })}</Text>}
        </Group>
        {place}
      </Stack>
      {evidence !== "" && (
        <Part label={t("columns.evidence")}>
          <Blocks blocks={parseBlocks(evidence)} context={links} />
        </Part>
      )}
      {disposition !== null && (
        <Part label={t("view.done")}>
          <Blocks blocks={parseBlocks(disposition)} context={links} />
        </Part>
      )}
      {actions != null && <DialogFooter justify="flex-start">{actions}</DialogFooter>}
    </Stack>
  );
};
