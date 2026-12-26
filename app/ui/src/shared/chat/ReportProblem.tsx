import type { ProblemReportRequest, ProblemReportResponse } from "@contracts/health";
import { HEALTH_PATHS } from "@contracts/health";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Button, Stack, Text } from "@mantine/core";
import { sendJson } from "@shared/api/client";
import { useFailureText } from "@shared/api/failure";
import { fillPath } from "@shared/api/paths";
import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";

/** The filled bug form for a problem. It writes nothing and sends nothing. */
export const writeProblemReport = (projectId: string, request: ProblemReportRequest) =>
  sendJson<ProblemReportResponse>(fillPath(HEALTH_PATHS.problemReports, { projectId }), "POST", request);

/**
 * A link to the filled bug form, asked for as soon as it appears so that a click opens it and no
 * pop-up is blocked. When the form could not be filled, it says why and a click tries again.
 */
export const ReportProblem = ({ projectId, ...problem }: Readonly<{ projectId: string } & ProblemReportRequest>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const failure = useFailureText();
  const report = useQuery({
    queryKey: QUERY_KEYS.problemReport(projectId, problem),
    queryFn: () => writeProblemReport(projectId, problem),
    staleTime: Infinity,
  });
  if (report.data !== undefined) {
    return (
      <Button component="a" href={report.data.url} target="_blank" rel="noreferrer" size="compact-sm" variant="default" data-testid="report-problem">
        {t("reportProblem")}
      </Button>
    );
  }
  return (
    <Stack gap={4}>
      <Button size="compact-sm" variant="default" loading={report.isFetching} data-testid="report-problem" onClick={() => { void report.refetch(); }}>
        {t("reportProblem")}
      </Button>
      {report.error !== null && (
        <Text size="sm" c="red">
          {t("reportFailed")} {failure(report.error)}
        </Text>
      )}
    </Stack>
  );
};
