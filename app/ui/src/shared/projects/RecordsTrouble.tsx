import type { ProjectRecords, ProjectSummary, RecordsTrouble as Trouble } from "@contracts/projects";
import { RECORDS_TROUBLES, RECORDS_WAYS } from "@contracts/projects";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack } from "@mantine/core";
import { useClick } from "@shared/catalog/use-click";
import { projectSetUpPath } from "@shared/project-tabs";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { useRecordsFolder } from "./RecordsFolder";
import { RecordsTroubleWords } from "./RecordsTroubleWords";
import { isToSetUp, recordsOf } from "./use-projects";

const BUTTON = "compact-sm";

/** The buttons that put it right, the likeliest first. */
const Remedies = ({ project, records, trouble }: Readonly<{ project: ProjectSummary; records: ProjectRecords; trouble: Trouble }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const open = useRecordsFolder();
  const { call, busy, error } = useClick();
  const choose = (way: "fresh" | "use") => open !== null && <Button size={BUTTON} variant="default" onClick={() => { open(project.id, { way, folder: "" }); }}>{t("records.trouble.choose")}</Button>;
  if (trouble.kind === RECORDS_TROUBLES.badLink) return choose(RECORDS_WAYS.use);
  if (trouble.kind === RECORDS_TROUBLES.unaccepted) {
    return (
      <>
        <Group gap="xs">
          <Button size={BUTTON} loading={busy !== null} onClick={() => { call("project.records.accept", { projectId: project.id, folder: records.folder }); }}>{t("records.trouble.accept")}</Button>
          {choose(RECORDS_WAYS.fresh)}
        </Group>
        {error !== null && <StateView state={{ kind: "failed", message: error }} />}
      </>
    );
  }
  const { left } = trouble;
  if (left !== null) {
    return open !== null && (
      <Group gap="xs">
        <Button size={BUTTON} onClick={() => { open(project.id, { way: RECORDS_WAYS.move, folder: records.folder }); }}>{t("records.trouble.move")}</Button>
        <Button size={BUTTON} variant="default" onClick={() => { open(project.id, { way: RECORDS_WAYS.use, folder: left }); }}>{t("records.trouble.keep")}</Button>
      </Group>
    );
  }
  return (
    <Group gap="xs">
      {isToSetUp(project) && <Button size={BUTTON} component={Link} to={projectSetUpPath(project.id)}>{t("records.trouble.setUp")}</Button>}
      {choose(RECORDS_WAYS.use)}
    </Group>
  );
};

/** Why a project's records folder cannot be used, and the buttons that put it right. Its own presses never open the project under it. */
export const RecordsTrouble = ({ project }: Readonly<{ project: ProjectSummary }>) => {
  const records = recordsOf(project);
  if (records === null || records.trouble === null) return null;
  const { trouble } = records;
  return (
    <Stack gap="xs" align="flex-start" maw="44rem" data-testid="records-trouble" onClick={(event) => { event.stopPropagation(); }}>
      <RecordsTroubleWords records={records} trouble={trouble} />
      <Remedies project={project} records={records} trouble={trouble} />
    </Stack>
  );
};
