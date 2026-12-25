import type { ProblemReportResponse } from "@contracts/health";
import { HEALTH_PATHS } from "@contracts/health";
import { NAMESPACES } from "@core/constants";
import { Button, Stack, Text } from "@mantine/core";
import { sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { useFailureText } from "@shared/api/failure";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

const REQUIRED = ["harness", "version", "host-version", "environment", "what-happened", "repro"] as const;

/** The filled bug form for a problem. It writes nothing and sends nothing. */
export const writeProblemReport = (projectId: string, request: { happened: string; steps: string; error: string; host?: string }) =>
  sendJson<ProblemReportResponse>(fillPath(HEALTH_PATHS.problemReports, { projectId }), "POST", request);

/** Whether the answer holds every required field of the form. */
export const reportReady = (report: ProblemReportResponse | null): report is ProblemReportResponse =>
  report !== null && report.url !== "" && REQUIRED.every((id) => (report.fields?.[id] ?? "") !== "");

/**
 * Asks for the filled bug form when it appears, and is a link to that form so a click opens it
 * and no pop-up is blocked. When the server gives none, a click tries again and says why.
 */
export const ReportProblem = ({ projectId, happened, steps, error }: Readonly<{ projectId: string; happened: string; steps: string; error: string }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const failure = useFailureText();
  const [report, setReport] = useState<ProblemReportResponse | null>(null);
  const [why, setWhy] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const ask = () => {
    setBusy(true);
    return writeProblemReport(projectId, { happened, steps, error })
      .then((answer) => {
        setReport(answer);
        setWhy(null);
      })
      .catch((cause: unknown) => {
        setReport(null);
        setWhy(failure(cause));
      })
      .finally(() => {
        setBusy(false);
      });
  };

  useEffect(() => {
    let gone = false;
    setBusy(true);
    void writeProblemReport(projectId, { happened, steps, error })
      .then((answer) => {
        if (gone) return;
        setReport(answer);
        setWhy(null);
      })
      .catch((cause: unknown) => {
        if (gone) return;
        setReport(null);
        setWhy(failure(cause));
      })
      .finally(() => {
        if (!gone) setBusy(false);
      });
    return () => {
      gone = true;
    };
  }, [projectId, happened, steps, error, failure]);

  if (reportReady(report)) {
    return (
      <Button component="a" href={report.url} target="_blank" rel="noreferrer" size="compact-sm" variant="default" data-testid="report-problem">
        {t("reportProblem")}
      </Button>
    );
  }

  return (
    <Stack gap={4}>
      <Button size="compact-sm" variant="default" loading={busy} data-testid="report-problem" onClick={() => { void ask(); }}>
        {t("reportProblem")}
      </Button>
      {why !== null && (
        <Text size="sm" c="red">
          {t("reportFailed")} {why}
        </Text>
      )}
    </Stack>
  );
};
