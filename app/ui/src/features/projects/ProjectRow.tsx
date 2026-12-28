import type { ListColumns } from "@shared/table/list-columns";
import type { ComputerFigures } from "@contracts/computer-use";
import { PROJECT_STATES, type ProjectOverview, type ProjectState, type ProjectSummary } from "@contracts/projects";
import { NAMESPACES } from "@core/constants";
import { Badge, Button, Group, Stack, Text } from "@mantine/core";
import type { ReactNode } from "react";
import { CardTitle } from "@shared/table/CardTitle";
import { PathText } from "@shared/ui/PathText";
import type { ColumnInput } from "@adapttable/mantine";
import type { TFunction } from "i18next";
import { IconFolder } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { OlderProject } from "@shared/projects/OlderProject";
import { RecordsTrouble } from "@shared/projects/RecordsTrouble";
import { ProjectMenu } from "./ProjectMenu";
import { ProjectNow, waitingDrafts } from "./ProjectNow";
import { ComputerCell, DraftsCell, PlansCell, ShiftsCell, StorageCell, WaitingCell } from "./project-cells";
import { StorageBadge } from "./StorageBadge";

const STATE_COLORS: Readonly<Record<ProjectState, string>> = {
  [PROJECT_STATES.ready]: "teal",
  [PROJECT_STATES.older]: "orange",
  [PROJECT_STATES.missing]: "red",
  [PROJECT_STATES.notSetUp]: "gray",
  [PROJECT_STATES.recordsGone]: "red",
  [PROJECT_STATES.linkWaits]: "orange",
};

/** What the list does to a project: opens its setup, or its removal. */
export interface ProjectTools {
  readonly setUp: (project: ProjectSummary) => void;
  readonly remove: (project: ProjectSummary) => void;
}

/** The one thing a project that is not ready needs: setting up, migrating, its records folder put right, or removing. */
const NextStep = ({ project, tools }: Readonly<{ project: ProjectSummary; tools: ProjectTools }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  if (project.state === PROJECT_STATES.notSetUp) {
    return (
      <Button size="compact-xs" variant="light" onClick={(event) => {
          event.stopPropagation();
          tools.setUp(project);
        }}>
        {t("add.setUp", { name: project.name })}
      </Button>
    );
  }
  if (project.state === PROJECT_STATES.older) return <OlderProject project={project} />;
  if (project.state === PROJECT_STATES.recordsGone || project.state === PROJECT_STATES.linkWaits) return <RecordsTrouble project={project} />;
  if (project.state !== PROJECT_STATES.missing) return null;
  return (
    <Button size="compact-xs" variant="subtle" color="red" onClick={(event) => {
        event.stopPropagation();
        tools.remove(project);
      }}>
      {t("removal.open")}
    </Button>
  );
};

/** A project's name; `above` names the folder it is in, when another project has the same name. */
const ProjectName = ({ name, above }: Readonly<{ name: string; above: string | undefined }>) => (
  <>
    {above !== undefined && <Text span inherit c="dimmed" fw={400}>{`${above}/`}</Text>}
    {name}
  </>
);

/** A cell about what goes on in a project; empty for one that is not ready. */
const NowCell = ({ now, children }: Readonly<{ now: ProjectOverview | undefined; children: (now: ProjectOverview) => ReactNode }>) => (now === undefined ? null : <>{children(now)}</>);

/** What a project's shifts use of the computer, sorted by memory: what a computer runs short of first. */
export const COMPUTER_COLUMN = "computer";
/** What runs in a project now, or ran last; it sorts by how many run. */
export const SHIFTS_COLUMN = "shifts";

/** What the projects table's columns read and say. */
interface ProjectColumnsOf {
  readonly t: TFunction<typeof NAMESPACES.projects>;
  readonly nextHeader: string;
  readonly shared: ListColumns;
  readonly tools: ProjectTools;
  readonly nowOf: (projectId: string) => ProjectOverview | undefined;
  readonly bytesOf: (projectId: string) => number | null;
  readonly highestOf: (projectId: string) => ComputerFigures | null;
  /** The folder that tells projects of one name apart, by project. */
  readonly apart: ReadonlyMap<string, string>;
}

/** The projects table's columns. */
export const projectsColumnsOf = ({ t, nextHeader, shared, tools, nowOf, bytesOf, highestOf, apart }: ProjectColumnsOf): ColumnInput<ProjectSummary>[] => [
  { key: "name", header: shared.name, sortable: true, sortValue: (project) => project.name, accessor: (project) => <Text size="sm" style={{ whiteSpace: "nowrap" }}><ProjectName name={project.name} above={apart.get(project.id)} /></Text> },
  {
    key: SHIFTS_COLUMN,
    header: t("columns.shifts"),
    sortable: true,
    sortValue: (project) => nowOf(project.id)?.running.length ?? null,
    accessor: (project) => <NowCell now={nowOf(project.id)}>{(now) => <ShiftsCell now={now} />}</NowCell>,
  },
  { key: COMPUTER_COLUMN, header: t("columns.computer"), sortable: true, sortValue: (project) => (nowOf(project.id)?.computer ?? highestOf(project.id))?.memory ?? null, accessor: (project) => <NowCell now={nowOf(project.id)}>{(now) => <ComputerCell now={now} highest={highestOf(project.id)} />}</NowCell> },
  { key: "waiting", header: t("columns.waiting"), sortable: true, sortValue: (project) => nowOf(project.id)?.openDecisions.total ?? 0, accessor: (project) => <NowCell now={nowOf(project.id)}>{(now) => <WaitingCell now={now} />}</NowCell> },
  { key: "plans", align: "end", header: t("columns.plans"), sortable: true, sortValue: (project) => nowOf(project.id)?.plansWaiting.length ?? 0, accessor: (project) => <NowCell now={nowOf(project.id)}>{(now) => <PlansCell now={now} />}</NowCell> },
  { key: "drafts", align: "end", header: t("columns.drafts"), sortable: true, sortValue: (project) => waitingDrafts(nowOf(project.id)), accessor: (project) => <NowCell now={nowOf(project.id)}>{(now) => <DraftsCell now={now} />}</NowCell> },
  { key: "storage", align: "end", header: t("columns.storage"), sortable: true, sortValue: (project) => bytesOf(project.id), accessor: (project) => (project.state === PROJECT_STATES.ready ? <StorageCell projectId={project.id} /> : null) },
  {
    key: "state",
    header: t("columns.state"),
    sortable: true,
    filter: { type: "select", external: true, options: Object.values(PROJECT_STATES).map((state) => ({ value: state, label: t(`state.${state}`) })) },
    accessor: (project) => (
      <Badge color={STATE_COLORS[project.state]} variant="light" data-testid="project-state">
        {t(`state.${project.state}`)}
      </Badge>
    ),
  },
  shared.created({ at: (project) => nowOf(project.id)?.created }),
  shared.updated({ at: (project) => nowOf(project.id)?.updated }),
  { key: "next", header: nextHeader, accessor: (project) => <Group gap="xs" wrap="nowrap" justify="flex-end"><NextStep project={project} tools={tools} />{project.state !== PROJECT_STATES.missing && <ProjectMenu project={project} onRemove={tools.remove} />}</Group> },
];

/** One project's card: its name, folder and state; a ready one opens its page, any other offers its next step. */
export const ProjectCard = ({ project, above, tools }: Readonly<{ project: ProjectSummary; above: string | undefined; tools: ProjectTools }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const ready = project.state === PROJECT_STATES.ready;
  return (
    <Stack gap="xs" data-testid="project-card">
      <Group justify="space-between" wrap="nowrap">
        <Group gap={8} wrap="nowrap" style={{ flex: 1, minWidth: 0 }}>
          <IconFolder size={18} color="var(--mantine-primary-color-filled)" style={{ flex: "none" }} />
          <CardTitle opens={ready} fw={600} truncate>
            <ProjectName name={project.name} above={above} />
          </CardTitle>
        </Group>
        {/* A ready project says what goes on in it; only another state needs a word of its own. */}
        {!ready && (
          <Badge color={STATE_COLORS[project.state]} variant="light" style={{ flex: "none" }} data-testid="project-state">
            {t(`state.${project.state}`)}
          </Badge>
        )}
        {project.state !== PROJECT_STATES.missing && <ProjectMenu project={project} onRemove={tools.remove} />}
      </Group>
      <PathText path={project.path} size="xs" c="dimmed" />
      {ready && <StorageBadge projectId={project.id} />}
      {ready ? (
        <ProjectNow projectId={project.id} />
      ) : (
        <Group justify="flex-end" mih={22}>
          <NextStep project={project} tools={tools} />
        </Group>
      )}
    </Stack>
  );
};
