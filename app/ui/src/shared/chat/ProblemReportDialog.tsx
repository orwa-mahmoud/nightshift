import { NAMESPACES } from "@core/constants";
import { Button, Code, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { Dialog } from "@shared/ui/Dialog";
import { DialogFooter } from "@shared/ui/DialogFooter";
import { useSyncExternalStore } from "react";
import { useTranslation } from "react-i18next";
import { hideReport, shownReport, subscribeReport } from "./problem-report";

const FIELD_ORDER = ["title", "harness", "version", "host-version", "environment", "what-happened", "repro"] as const;
const FIELD_LABEL = {
  title: "reportFields.title",
  harness: "reportFields.harness",
  version: "reportFields.version",
  "host-version": "reportFields.hostVersion",
  environment: "reportFields.environment",
  "what-happened": "reportFields.whatHappened",
  repro: "reportFields.repro",
} as const;

/** The report an agent wrote, over the page: every field's exact text, what was taken out, and the person's click that opens the form. */
export const ProblemReportDialog = () => {
  const { t } = useTranslation(NAMESPACES.health);
  const format = useFormat();
  const report = useSyncExternalStore(subscribeReport, shownReport, shownReport);
  if (report === null) return null;
  return (
    <Dialog opened onClose={hideReport} size="lg" title={t("reportTitle")} centered>
      <Stack gap="md" data-testid="problem-report-dialog">
        {FIELD_ORDER.map((id) => (
          <Stack key={id} gap={4}>
            <Text size="sm" fw={600}>
              {t(FIELD_LABEL[id])}
            </Text>
            <Code block dir="ltr">
              {report.fields[id]}
            </Code>
          </Stack>
        ))}
        <Text size="sm">
          {report.removed.length === 0 ? t("reportNothingRemoved") : t("reportRemoved", { kinds: format.list(report.removed.map((kind) => t(`reportKinds.${kind}`))) })}
        </Text>
        <DialogFooter>
          <Button component="a" href={report.url} target="_blank" rel="noreferrer" data-testid="open-problem-form">
            {t("openForm")}
          </Button>
        </DialogFooter>
      </Stack>
    </Dialog>
  );
};
