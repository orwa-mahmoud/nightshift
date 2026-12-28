import type { ProjectRecords, ProjectSummary, RecordsResponse, RecordsWay } from "@contracts/projects";
import { PROJECT_STATES, RECORDS_WAYS } from "@contracts/projects";
import { NAMESPACES } from "@core/constants";
import { Alert, Button, Code, Radio, Stack, Switch, Text } from "@mantine/core";
import { useFailureText } from "@shared/api/failure";
import { useClick } from "@shared/catalog/use-click";
import { Dialog } from "@shared/ui/Dialog";
import { DialogFooter } from "@shared/ui/DialogFooter";
import { PathText } from "@shared/ui/PathText";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useFolderCheck, useRefusals } from "./folder-check";
import { FolderField } from "./FolderField";
import { type RecordsChange, type RecordsStart, useRecordsPreview } from "./records";
import { RecordsTroubleWords } from "./RecordsTroubleWords";
import { recordsNameOf, recordsOf } from "./use-projects";
import { usePathInWords } from "./use-shown-path";

/** The ways to change the folder, in the order they are offered. */
const WAYS = [RECORDS_WAYS.move, RECORDS_WAYS.fresh, RECORDS_WAYS.use] as const;

/** Where a project keeps the records it has; null before it is set up, and from a core that only names the folder. */
const keptRecords = (project: ProjectSummary): ProjectRecords | null => (project.state === PROJECT_STATES.notSetUp ? null : recordsOf(project));

/** The ways open to a project: one without records can only take some into use, and a folder that is not there can only be moved while its records are still somewhere. */
const waysOf = (project: ProjectSummary): readonly RecordsWay[] => {
  if (project.state === PROJECT_STATES.notSetUp) return [RECORDS_WAYS.use];
  const trouble = recordsOf(project)?.trouble ?? null;
  return WAYS.filter((way) => way !== RECORDS_WAYS.move || trouble?.left !== null);
};

/** The folder in use and what chose it, with the one the project's link names when that is another; or why the chosen one cannot be used. */
const InUse = ({ records }: Readonly<{ records: ProjectRecords }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const written = usePathInWords();
  if (records.trouble !== null) return <Alert color="orange" variant="light" data-testid="records-in-use"><RecordsTroubleWords records={records} trouble={records.trouble} /></Alert>;
  return (
    <Stack gap={4} data-testid="records-in-use">
      <Text size="sm">{t("records.holds")}</Text>
      <PathText path={records.folder} size="sm" fw={600} />
      <Text size="sm" c="dimmed">{t(`records.chosenBy.${records.chosenBy}`)}</Text>
      {records.other !== null && <Text size="sm">{t("records.differs", { other: written(records.other) })}</Text>}
    </Stack>
  );
};

/** The core's own list of what it does, a press away. */
const Lines = ({ said }: Readonly<{ said: string }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const [listed, setListed] = useState(false);
  if (said === "") return null;
  return (
    <>
      <Button variant="subtle" size="compact-xs" style={{ alignSelf: "flex-start" }} aria-expanded={listed} onClick={() => { setListed(!listed); }}>
        {t(listed ? "migrate.hide" : "migrate.show")}
      </Button>
      {listed && <Code block dir="ltr" mah={320} style={{ overflow: "auto" }}>{said}</Code>}
    </>
  );
};

/** What a change will do, in plain words; or what stands in its way. */
const Preview = ({ answer, change, records }: Readonly<{ answer: RecordsResponse; change: RecordsChange; records: ProjectRecords | null }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const refusals = useRefusals();
  const written = usePathInWords();
  if (!answer.able) {
    return (
      <Alert color="orange" variant="light" data-testid="records-blocked">
        <Stack gap="xs">
          {answer.atWork.length === 0 && <Text size="sm">{t("records.blocked")}</Text>}
          {refusals(answer).map((reason) => <Text key={reason} size="sm" dir="auto" style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>{reason}</Text>)}
        </Stack>
      </Alert>
    );
  }
  const [from, to] = [written(answer.from), written(answer.to)];
  return (
    <Stack gap="xs" data-testid="records-preview">
      <Text size="sm">{t(`records.ways.${change.way}.does`, { from, to })}</Text>
      {change.way !== RECORDS_WAYS.move && records?.trouble === null && <Text size="sm">{t("records.stays", { from })}</Text>}
      {change.shareLink === true && <Text size="sm">{t("records.shares")}</Text>}
      <Lines said={answer.said} />
    </Stack>
  );
};

/** The change made: which folder the project uses now, and what is left for the person to commit. */
const Changed = ({ answer, change, onClose }: Readonly<{ answer: RecordsResponse; change: RecordsChange; onClose: () => void }>) => {
  const { t } = useTranslation();
  const { t: tProjects } = useTranslation(NAMESPACES.projects);
  const written = usePathInWords();
  const folder = recordsNameOf(answer.project) ?? answer.to;
  return (
    <Stack gap="md">
      <Alert color="teal" variant="light" data-testid="records-changed">
        <Stack gap="xs">
          <Text size="sm">{tProjects("records.done", { name: answer.project.name, folder: written(folder) })}</Text>
          {change.shareLink === true && <Text size="sm">{tProjects("records.shares")}</Text>}
          {change.way === RECORDS_WAYS.move && <Text size="sm">{tProjects("records.commit")}</Text>}
        </Stack>
      </Alert>
      <Lines said={answer.said} />
      <DialogFooter><Button onClick={onClose}>{t("actions.close")}</Button></DialogFooter>
    </Stack>
  );
};

interface ChangeProps {
  readonly project: ProjectSummary;
  readonly start: RecordsStart | undefined;
  readonly onClose: () => void;
}

/** One project's records folder: the one in use, a change of it chosen, what that will do, and the change once the person agrees. */
const Change = ({ project, start, onClose }: ChangeProps) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const { t: tCommon } = useTranslation();
  const failure = useFailureText();
  const { click, busy, error, result } = useClick();
  const records = keptRecords(project);
  const ways = waysOf(project);
  const before = recordsOf(project)?.before ?? [];
  const [way, setWay] = useState<RecordsWay>(start?.way ?? ways[0] ?? RECORDS_WAYS.fresh);
  const [folder, setFolder] = useState(start?.folder ?? "");
  const [shareLink, setShareLink] = useState(false);
  const change: RecordsChange = { way, folder: folder.trim(), ...(shareLink ? { shareLink } : {}) };
  // Opened at a change that is filled in, it says at once what that change does.
  const [looking, setLooking] = useState(change.folder !== "");
  const preview = useRecordsPreview(project.id, looking && result === undefined ? change : null);
  const check = useFolderCheck(project.id, way, looking ? null : change.folder);
  const choose = (value: string) => {
    const chosen = ways.find((each) => each === value);
    if (chosen === undefined) return;
    setWay(chosen);
    // An earlier folder is offered only as one to use again: nothing is moved into it or begun in it.
    if (chosen === RECORDS_WAYS.use && change.folder === "") setFolder(before[0] ?? "");
    else if (chosen !== RECORDS_WAYS.use && before.includes(change.folder)) setFolder("");
  };
  const make = async () => {
    if (!(await click("project.records.change", { projectId: project.id, ...change }))) void preview.refetch();
  };
  // A reason the preview gives already is said once.
  const isSaid = error !== null && preview.data?.able === false && error.includes(preview.data.said);
  if (result !== undefined) return <Changed answer={result as RecordsResponse} change={change} onClose={onClose} />;
  if (looking) {
    return (
      <Stack gap="md">
        <QueryState isPending={preview.isPending} error={preview.error} hasData={preview.data !== undefined} onRetry={() => void preview.refetch()} {...(preview.error === null ? {} : { failureMessage: failure(preview.error) })}>
          {preview.data !== undefined && <Preview answer={preview.data} change={change} records={records} />}
        </QueryState>
        <DialogFooter note={error !== null && !isSaid && <StateView state={{ kind: "failed", message: error }} />}>
          <Button variant="default" disabled={busy !== null} onClick={() => { setLooking(false); }}>{tCommon("actions.back")}</Button>
          {preview.data?.able === false && <Button variant="default" loading={preview.isFetching} onClick={() => void preview.refetch()}>{t("migrate.again")}</Button>}
          <Button loading={busy !== null} disabled={preview.data?.able !== true} onClick={() => void make()}>{t(`records.ways.${way}.go`)}</Button>
        </DialogFooter>
      </Stack>
    );
  }
  return (
    <form onSubmit={(event) => { event.preventDefault(); setLooking(true); }}>
      <Stack gap="md">
        {records !== null && <InUse records={records} />}
        <Radio.Group label={t("records.what")} value={way} onChange={choose}>
          <Stack gap="xs" mt="xs">
            {ways.map((each) => <Radio key={each} value={each} label={t(`records.ways.${each}.label`)} description={t(`records.ways.${each}.hint`)} />)}
          </Stack>
        </Radio.Group>
        {way === RECORDS_WAYS.use && before.length > 0 && (
          <Stack gap={4} align="flex-start" data-testid="records-before">
            <Text size="sm" fw={500}>{t("records.before")}</Text>
            {before.map((earlier) => (
              <Button key={earlier} variant="subtle" size="compact-sm" maw="100%" aria-pressed={folder === earlier} onClick={() => { setFolder(earlier); }}>
                <PathText path={earlier} size="sm" />
              </Button>
            ))}
          </Stack>
        )}
        <FolderField label={t(`records.ways.${way}.folder`)} hint={t("records.folderHint")} value={folder} check={check} required autoFocus onChange={setFolder} />
        <Switch label={t("records.share.label")} description={t("records.share.hint")} checked={shareLink} onChange={(event) => { setShareLink(event.currentTarget.checked); }} />
        <Text size="xs" c="dimmed">{t("records.nothingYet")}</Text>
        <DialogFooter>
          <Button type="submit" disabled={change.folder === ""}>{t("records.look")}</Button>
        </DialogFooter>
      </Stack>
    </form>
  );
};

/** The dialog that says where a project keeps its records and changes it; nothing changes before the person has seen what it does. */
export const RecordsFolderDialog = ({ project, start, onClose }: Readonly<Omit<ChangeProps, "project"> & { project: ProjectSummary | undefined }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  return (
    <Dialog opened={project !== undefined} onClose={onClose} title={project === undefined ? "" : t("records.title", { name: project.name })} size="lg">
      {project !== undefined && <Change key={project.id} project={project} start={start} onClose={onClose} />}
    </Dialog>
  );
};
