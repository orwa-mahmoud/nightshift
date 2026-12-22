import { ERROR_CODES } from "@contracts/api";
import { RECEIPT_STATUSES } from "@contracts/catalog";
import { ADD_OUTCOMES, type AddProjectResponse, type ProjectSummary } from "@contracts/projects";
import { NAMESPACES } from "@core/constants";
import { Alert, Button, Group, Stack, Text } from "@mantine/core";
import { reportUnexplained, useFailureText } from "@shared/api/failure";
import { clickCall, useCatalog } from "@shared/catalog/context";
import { useReceiptProblem } from "@shared/catalog/receipt-problem";
import { FolderDialog, type Taken } from "@shared/folders/FolderDialog";
import { projectById, useProjects } from "@shared/projects/use-projects";
import { PathText } from "@shared/ui/PathText";
import { useState } from "react";
import { useTranslation } from "react-i18next";

/** A folder that was not added, because it is a project of the list, or is inside a project that has records. */
interface Standing {
  readonly outcome: typeof ADD_OUTCOMES.already | typeof ADD_OUTCOMES.inside;
  /** The folder that was to be added. */
  readonly folder: string;
  /** The project it is, or is inside of. */
  readonly project: ProjectSummary;
}

/** Why a folder was not added when a project answers for it already; null when it was. */
const standingOf = (folder: string, { outcome, project }: AddProjectResponse): Standing | null =>
  outcome === ADD_OUTCOMES.already || outcome === ADD_OUTCOMES.inside ? { outcome, folder, project } : null;

/** Says which project answers for the folder already, and offers to open that one, or to add the folder all the same when it is only inside it. */
const AnsweredBy = ({ standing, busy, onOpen, onAddOwn }: Readonly<{ standing: Standing; busy: boolean; onOpen: () => void; onAddOwn: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const { outcome, project } = standing;
  return (
    <Alert color="blue" variant="light" role="status" data-testid="folder-standing">
      <Stack gap="xs">
        <Text size="sm">{t(`add.${outcome}`, { name: project.name })}</Text>
        <PathText path={project.path} size="xs" c="dimmed" />
        <Group gap="xs">
          <Button size="xs" autoFocus loading={busy} onClick={onOpen}>
            {t("add.openNamed", { name: project.name })}
          </Button>
          {outcome === ADD_OUTCOMES.inside && (
            <Button size="xs" variant="default" disabled={busy} onClick={onAddOwn}>
              {t("add.own")}
            </Button>
          )}
        </Group>
      </Stack>
    </Alert>
  );
};

interface Props {
  readonly opened: boolean;
  readonly onClose: () => void;
  readonly onAdded: (project: ProjectSummary) => void;
  /** Opens a project of the list. */
  readonly onOpen: (projectId: string) => void;
}

/** Picks a folder and adds it to the person's projects through the catalog. A folder that a project of the list answers for already opens that one instead. */
export const AddProjectDialog = ({ opened, onClose, onAdded, onOpen }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const { t: tCommon } = useTranslation();
  const catalog = useCatalog();
  const problemOf = useReceiptProblem();
  const failure = useFailureText();
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [standing, setStanding] = useState<Standing | null>(null);
  const projects = useProjects();
  const forget = () => {
    setError(null);
    setStanding(null);
  };
  const open = (projectId: string) => {
    forget();
    onOpen(projectId);
  };

  /** Adds a folder and answers what came of it; null when it failed, which is then on the screen. */
  const add = async (folder: string, own: boolean): Promise<AddProjectResponse | null> => {
    setError(null);
    setBusy(true);
    try {
      const receipt = await catalog.execute(clickCall("project.add", { path: folder, ...(own ? { own } : {}) }));
      if (receipt.status === RECEIPT_STATUSES.executed) return receipt.result as AddProjectResponse;
      setError(receipt.code === ERROR_CODES.invalidRequest ? tCommon("folders.unreadable") : problemOf(receipt));
    } catch (cause: unknown) {
      reportUnexplained(cause, "project.add");
      setError(failure(cause));
    } finally {
      setBusy(false);
    }
    return null;
  };
  const addFolder = async (folder: string, own = false) => {
    // The offer to add it as its own project stays until that is done.
    if (!own) setStanding(null);
    const answer = await add(folder, own);
    if (answer === null) return;
    const answeredBy = standingOf(folder, answer);
    setStanding(answeredBy);
    if (answeredBy !== null) return;
    onAdded(answer.project);
    onClose();
  };
  /** Opens the project that answers for the folder; one that is not on the list yet is added first. */
  const openStanding = async ({ project }: Standing) => {
    if (projectById(projects.data, project.id) === undefined && (await add(project.path, false)) === null) return;
    open(project.id);
  };
  /** A folder that is a project of the list is opened there, not added again. */
  const listedAs = (folder: Readonly<{ path: string; projectId?: string | null }>): Taken | null => {
    const { projectId } = folder;
    if (projectId == null) return null;
    const name = projectById(projects.data, projectId)?.name ?? folder.path;
    return { badge: t("add.inList"), says: t("add.already", { name }), button: t("add.openProject"), label: t("add.openNamed", { name }), onPress: () => { open(projectId); } };
  };
  const close = () => {
    forget();
    onClose();
  };

  return (
    <FolderDialog opened={opened} title={t("add.title")} error={error} busy={busy} takenAs={listedAs} onChange={forget} onClose={close} onPick={(folder) => void addFolder(folder)}>
      {standing !== null && <AnsweredBy standing={standing} busy={busy} onOpen={() => void openStanding(standing)} onAddOwn={() => void addFolder(standing.folder, true)} />}
    </FolderDialog>
  );
};
