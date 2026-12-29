import type { CloseFindingRequest, FindingDraftResponse, FindingsResponse, OpenFinding } from "@contracts/findings";
import { FINDING_PATHS } from "@contracts/findings";
import { QUERY_KEYS } from "@core/constants";
import { getJson, sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { useProjectNames } from "@shared/project-names";
import { useProjectsOf, useStandingOf } from "@shared/projects/across-projects";
import { queryOptions, useQueries } from "@tanstack/react-query";

const findingsQuery = (projectId: string) =>
  queryOptions({ queryKey: QUERY_KEYS.findings(projectId), queryFn: ({ signal }) => getJson<FindingsResponse>(fillPath(FINDING_PATHS.findings, { projectId }), signal) });

/** A finding with the project it is in. */
export interface ProjectFinding extends OpenFinding {
  readonly projectId: string;
  readonly projectName: string;
}

/** What tells one finding from every other, in any project. */
export const findingKey = ({ projectId, id }: ProjectFinding): string => `${projectId}/${id}`;

/** One project's open findings or, with none named, every ready project's. */
export const useFindingsOf = (projectId: string | undefined) => {
  const asked = useProjectsOf(projectId);
  const { projects } = asked;
  const names = useProjectNames();
  const results = useQueries({ queries: projects.map(({ id }) => findingsQuery(id)) });
  const findings: ProjectFinding[] = results.flatMap((result, index) => {
    const project = projects[index];
    return project === undefined || result.data === undefined ? [] : result.data.findings.map((finding) => ({ ...finding, projectId: project.id, projectName: names.get(project.id) ?? project.name }));
  });
  return { ...useStandingOf(asked, results), findings };
};

/** `findings` by the project each is in, for what is asked of one project at a time. */
export const byProject = (findings: readonly ProjectFinding[]): readonly { readonly projectId: string; readonly findingIds: readonly string[] }[] =>
  [...new Set(findings.map(({ projectId }) => projectId))].map((projectId) => ({ projectId, findingIds: findings.filter((finding) => finding.projectId === projectId).map(({ id }) => id) }));

export const closeFinding = (projectId: string, findingId: string, request: CloseFindingRequest) =>
  sendJson<FindingsResponse>(fillPath(FINDING_PATHS.close, { projectId, findingId }), "POST", request);

/** Keeps a finding for later as a draft; asked again, it answers with the same draft. */
export const keepFinding = (projectId: string, findingId: string) => sendJson<FindingDraftResponse>(fillPath(FINDING_PATHS.draft, { projectId, findingId }), "POST", {});
