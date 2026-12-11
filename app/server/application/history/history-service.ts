import type { HistorySubject, ProjectHistory, UsageFilter, UsageOverview } from "../../../contracts/history.js";
import { PROJECT_STATES, type ProjectSummary } from "../../../contracts/projects.js";
import { parseHistoryIndex } from "../../domain/history/history-index.js";
import { attribute, rollUp, rollUpFiltered, type AttributedSession } from "../../domain/history/roll-up.js";
import { dedupeSessions } from "../../domain/history/sessions.js";
import type { ProjectsQuery } from "../projects/projects-service.js";

export interface RunRecords {
  readonly name: string;
  readonly filed: boolean;
  readonly member: string | null;
  readonly lines: readonly string[];
}

export interface ProjectRecords {
  readonly indexText: string | null;
  readonly subjects: readonly HistorySubject[];
  readonly runs: readonly RunRecords[];
}

/** The project's history files. Anything unreadable is left out; the rest is still returned. */
export interface HistoryRecords {
  read(projectPath: string): Promise<ProjectRecords>;
}

export interface HistoryQuery {
  overview(filter?: UsageFilter): Promise<UsageOverview>;
  project(projectId: string): Promise<ProjectHistory | undefined>;
}

const sessionsOf = (project: ProjectSummary, records: ProjectRecords): AttributedSession[] => {
  const sessions: AttributedSession[] = [];
  for (const run of records.runs) {
    for (const spend of dedupeSessions(run.lines)) {
      sessions.push(attribute(spend, { projectId: project.id, projectName: project.name, run: run.name, filed: run.filed, teammate: run.member }));
    }
  }
  return sessions;
};

const historyOf = (project: ProjectSummary, records: ProjectRecords): ProjectHistory => {
  const parsed = records.indexText === null ? { entries: [], condensed: null } : parseHistoryIndex(records.indexText);
  return {
    projectId: project.id,
    name: project.name,
    entries: parsed.entries,
    condensed: parsed.condensed,
    subjects: records.subjects,
    usage: rollUp(sessionsOf(project, records)),
  };
};

export class HistoryService implements HistoryQuery {
  readonly #projects: ProjectsQuery;
  readonly #records: HistoryRecords;

  constructor(projects: ProjectsQuery, records: HistoryRecords) {
    this.#projects = projects;
    this.#records = records;
  }

  async overview(filter: UsageFilter = {}): Promise<UsageOverview> {
    const sessions: AttributedSession[] = [];
    for (const project of this.#ready()) sessions.push(...sessionsOf(project, await this.#records.read(project.path)));
    return rollUpFiltered(sessions, filter);
  }

  async project(projectId: string): Promise<ProjectHistory | undefined> {
    const project = this.#projects.list().projects.find((item) => item.id === projectId);
    if (project === undefined) return undefined;
    if (project.state !== PROJECT_STATES.ready) return historyOf(project, { indexText: null, subjects: [], runs: [] });
    return historyOf(project, await this.#records.read(project.path));
  }

  #ready(): readonly ProjectSummary[] {
    return this.#projects.list().projects.filter((project) => project.state === PROJECT_STATES.ready);
  }
}
