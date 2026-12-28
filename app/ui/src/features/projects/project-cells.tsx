import { STORAGE_COLOURS, STORAGE_STATES } from "@contracts/health";
import type { ShiftComputerUse } from "@contracts/computer-use";
import type { ProjectOverview } from "@contracts/projects";
import { NAMESPACES } from "@core/constants";
import { Anchor, type AnchorProps, Box, Group, Stack, Text } from "@mantine/core";
import { useFigureWords } from "@shared/computer-use/figure-words";
import { useFormat } from "@shared/format";
import { projectComputerPath, projectTabPath } from "@shared/project-tabs";
import { useProjectStorage } from "@shared/projects/use-project-storage";
import { LINE_ICON } from "@shared/ui/IconLine";
import { IconBug, IconGavel } from "@tabler/icons-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { ProjectShifts, waitingDrafts } from "./ProjectNow";
import { ProjectStorageLine } from "./ProjectStorageLine";
import { storageHealthTo } from "./StorageBadge";

/** The most room the words of one cell take before they go on over a new line, in pixels. */
const WORDS_WIDTH = 156;

/** A cell of words, as wide as they are up to `WORDS_WIDTH`. */
const Words = ({ children }: Readonly<{ children: ReactNode }>) => <Box w="max-content" maw={WORDS_WIDTH}>{children}</Box>;

/** One figure under a column's head, leading to what it counts; `words` say it whole, on hover and to a screen reader. */
const FigureLink = ({ to, words, children, ...text }: Readonly<{ to: string; words: string; children: ReactNode } & AnchorProps>) => (
  <Anchor component={Link} to={to} size="sm" c="inherit" title={words} aria-label={words} onClick={(event) => { event.stopPropagation(); }} {...text}>
    {children}
  </Anchor>
);

type Now = Readonly<{ now: ProjectOverview }>;

/** The shifts running in a project. */
export const ShiftsCell = ({ now }: Now) => <Words><ProjectShifts now={now} wraps /></Words>;

/** How many there are of one thing, 0 when there is none; with `icon`, told apart from another count in the same cell. */
const Count = ({ count, to, words, icon, strong = false }: Readonly<{ count: number; to: string; words: string; icon?: ReactNode; strong?: boolean }>) => {
  const format = useFormat();
  const weight = strong && count > 0 ? { fw: 600 } : {};
  const figure = <FigureLink to={to} words={words} {...weight} {...(count === 0 ? { c: "dimmed" } : {})}>{format.compact(count)}</FigureLink>;
  return icon === undefined ? figure : <Group gap={6} wrap="nowrap">{icon}{figure}</Group>;
};

/** How many decisions and findings of a project wait for the person. */
export const WaitingCell = ({ now }: Now) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const decisions = now.openDecisions.total;
  const findings = now.openFindings.total;
  return (
    <Group gap="sm" wrap="nowrap">
      <Count strong count={decisions} to={projectTabPath(now.projectId, "decisions")} words={t("now.decisions", { count: decisions })} icon={<IconGavel size={LINE_ICON} color="var(--mantine-color-blue-6)" style={{ flex: "none" }} />} />
      <Count count={findings} to={projectTabPath(now.projectId, "findings")} words={t("now.findings", { count: findings })} icon={<IconBug size={LINE_ICON} color="var(--mantine-color-dimmed)" style={{ flex: "none" }} />} />
    </Group>
  );
};

/** How many shifts a project has planned and not started. */
export const PlansCell = ({ now }: Now) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const count = now.plansWaiting.length;
  return <Count count={count} to={projectTabPath(now.projectId, "plans")} words={t("now.plans", { count })} />;
};

/** How many drafts, ideas and timed orders a project keeps for later. */
export const DraftsCell = ({ now }: Now) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const count = waitingDrafts(now);
  return <Count count={count} to={projectTabPath(now.projectId, "drafts")} words={t("now.drafts", { count })} />;
};

/** What a project's running shifts use of the computer together; while none does, the highest its last shift used, said to be that. */
export const ComputerCell = ({ now, last }: Now & Readonly<{ last: ShiftComputerUse | null }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const { line } = useFigureWords();
  const running = now.computer == null ? "" : line(now.computer, now.computer);
  const figures = running === "" && last?.highest != null ? line(last.highest, last.limits) : running;
  if (figures === "") return null;
  return (
    <Words>
      <Stack gap={0}>
        <FigureLink to={projectComputerPath(now.projectId)} words={figures}>{figures}</FigureLink>
        {running === "" && <Text size="xs" c="dimmed">{t("now.lastHighest")}</Text>}
      </Stack>
    </Words>
  );
};

/** How much room a project's Nightshift folder takes, in red over one of its limits. */
export const StorageCell = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const format = useFormat();
  const storage = useProjectStorage(projectId).data;
  if (storage?.state !== STORAGE_STATES.measured || storage.bytes === null) return <ProjectStorageLine projectId={projectId} />;
  const size = format.bytes(storage.bytes);
  const over = storage.colour === STORAGE_COLOURS.warn || storage.colour === STORAGE_COLOURS.alert ? storage.colour : null;
  return (
    <FigureLink to={storageHealthTo(projectId)} words={t(`storage.${over ?? "used"}`, { size })} style={{ whiteSpace: "nowrap" }} {...(over === null ? {} : { c: "red", fw: 600 })}>
      {size}
    </FigureLink>
  );
};
