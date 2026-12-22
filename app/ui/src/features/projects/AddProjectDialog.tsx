import { ERROR_CODES } from "@contracts/api";
import { ADD_OUTCOMES, type AddProjectResponse, type FolderEntry, type ProjectSummary } from "@contracts/projects";
import { CHECK_AFTER_MS, NAMESPACES } from "@core/constants";
import { ActionIcon, Alert, Badge, Box, Button, Group, ScrollArea, Stack, Text, TextInput, Tooltip, UnstyledButton } from "@mantine/core";
import { Dialog } from "@shared/ui/Dialog";
import { errorCodeOf } from "@shared/api/client";
import { reportUnexplained, useFailureText } from "@shared/api/failure";
import { clickCall, useCatalog } from "@shared/catalog/context";
import { projectById, useProjects } from "@shared/projects/use-projects";
import { PathText } from "@shared/ui/PathText";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { IconArrowUp, IconFolder, IconHome } from "@tabler/icons-react";
import { useDebouncedValue } from "@mantine/hooks";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useFolders } from "./api";
import { useReceiptProblem } from "@shared/catalog/receipt-problem";
import { WholePath } from "@shared/projects/WholePath";
import { RECEIPT_STATUSES } from "@contracts/catalog";

/** The project of the list that a folder is. */
interface Listed {
  readonly id: string;
  readonly name: string;
}

interface FolderRowProps {
  readonly entry: FolderEntry;
  /** Null for a folder that is not on the list. */
  readonly listed: Listed | null;
  readonly onOpen: () => void;
  readonly onAdd: () => void;
  readonly onOpenProject: (projectId: string) => void;
}

/** One folder: a press on its name opens it below, and its button adds it, or opens the project it is when it is on the list. */
const FolderRow = ({ entry, listed, onOpen, onAdd, onOpenProject }: Readonly<FolderRowProps>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  return (
    <Group justify="space-between" wrap="nowrap" gap="xs" data-testid="folder-row">
      <UnstyledButton onClick={onOpen} style={{ flex: 1, minWidth: 0 }}>
        <Group gap="xs" wrap="nowrap">
          <IconFolder size={16} />
          <Text size="sm" truncate>
            {entry.name}
          </Text>
          {(listed !== null || entry.hasNightshift) && (
            <Badge size="xs" variant="light" color="teal" style={{ flex: "none" }}>
              {t(listed === null ? "add.hasNightshift" : "add.inList")}
            </Badge>
          )}
        </Group>
      </UnstyledButton>
      <Button
        size="compact-xs"
        variant="light"
        style={{ flex: "none" }}
        aria-label={listed === null ? t("add.pickNamed", { name: entry.name }) : t("add.openNamed", { name: listed.name })}
        onClick={listed === null ? onAdd : () => { onOpenProject(listed.id); }}
      >
        {t(listed === null ? "add.pick" : "add.openProject")}
      </Button>
    </Group>
  );
};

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

/**
 * Picks a folder the server lists, from home or a pasted path, and adds it through the catalog. A
 * browser cannot hand over a real path, so the server reads the folders. A folder that a project of the
 * list answers for already opens that one instead.
 */
export const AddProjectDialog = ({ opened, onClose, onAdded, onOpen }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const catalog = useCatalog();
  const problemOf = useReceiptProblem();
  const failure = useFailureText();
  const [path, setPath] = useState<string | null>(null);
  // What the person wrote in the path box; until they write, it shows the folder listed.
  const [typed, setTyped] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [standing, setStanding] = useState<Standing | null>(null);
  const projects = useProjects();
  const folders = useFolders(path, opened);
  const listing = folders.data;
  const written = typed ?? listing?.path ?? "";
  // A typed folder is looked for before anything is pressed; the one opened below says there how it stands.
  const [settled] = useDebouncedValue(typed, CHECK_AFTER_MS);
  const isLookedFor = settled !== null && settled === typed && settled.trim() !== "" && settled !== path;
  const typedFolder = useFolders(settled, opened && isLookedFor);
  const problem = isLookedFor && errorCodeOf(typedFolder.error) === ERROR_CODES.invalidRequest ? t("add.unreadable") : null;
  const isListedBelow = typed === null || typed === path;
  const isUnreadable = problem !== null || (isListedBelow && errorCodeOf(folders.error) === ERROR_CODES.invalidRequest);
  const listedAs = ({ path: place, projectId }: Pick<FolderEntry, "path" | "projectId">): Listed | null =>
    projectId == null ? null : { id: projectId, name: projectById(projects.data, projectId)?.name ?? place };
  const typedListing = isLookedFor ? typedFolder.data : undefined;
  const named = isListedBelow ? listing : typedListing;
  const listedHere = named === undefined ? null : listedAs(named);
  const forget = () => {
    setError(null);
    setStanding(null);
  };
  const go = (folder: string | null) => {
    forget();
    setTyped(null);
    setPath(folder);
  };

  /** Adds a folder and answers what came of it; null when it failed, which is then on the screen. */
  const add = async (folder: string, own: boolean): Promise<AddProjectResponse | null> => {
    setError(null);
    setBusy(true);
    try {
      const receipt = await catalog.execute(clickCall("project.add", { path: folder, ...(own ? { own } : {}) }));
      if (receipt.status === RECEIPT_STATUSES.executed) return receipt.result as AddProjectResponse;
      setError(receipt.code === ERROR_CODES.invalidRequest ? t("add.unreadable") : problemOf(receipt));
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
    setTyped(null);
    onClose();
  };
  const open = (projectId: string) => {
    forget();
    setTyped(null);
    onOpen(projectId);
  };
  /** Opens the project that answers for the folder; one that is not on the list yet is added first. */
  const openStanding = async ({ project }: Standing) => {
    if (projectById(projects.data, project.id) === undefined && (await add(project.path, false)) === null) return;
    open(project.id);
  };
  const close = () => {
    forget();
    onClose();
  };

  return (
    <Dialog opened={opened} onClose={close} size="lg" title={t("add.title")}>
      <Stack gap="sm">
        <Group gap="xs" align="flex-end" wrap="nowrap">
          <TextInput
            style={{ flex: 1 }}
            label={t("add.path")}
            description={t("add.pathHint")}
            value={written}
            onChange={(event) => {
              setStanding(null);
              setTyped(event.currentTarget.value);
            }}
            onKeyDown={(event) => { if (event.key === "Enter") setPath(written); }}
            error={problem}
            data-autofocus
            dir="ltr"
          />
          <Button variant="default" onClick={() => { setPath(written); }}>
            {t("add.go")}
          </Button>
        </Group>
        {typedListing !== undefined && <WholePath path={typedListing.path} />}
        <Group gap="xs">
          <Tooltip label={t("add.home")}>
            <ActionIcon variant="subtle" aria-label={t("add.home")} onClick={() => { go(listing?.home ?? null); }}>
              <IconHome size={16} />
            </ActionIcon>
          </Tooltip>
          <Tooltip label={t("add.up")}>
            <ActionIcon variant="subtle" aria-label={t("add.up")} disabled={listing?.parent == null} onClick={() => { go(listing?.parent ?? null); }}>
              <IconArrowUp size={16} />
            </ActionIcon>
          </Tooltip>
          {/* The folder the box names, opened below or not. */}
          {listedHere === null ? (
            <Button size="xs" ml="auto" loading={busy} disabled={written.trim() === "" || isUnreadable} onClick={() => void addFolder(written.trim())}>
              {t("add.here")}
            </Button>
          ) : (
            <Button size="xs" ml="auto" onClick={() => { open(listedHere.id); }}>
              {t("add.openProject")}
            </Button>
          )}
        </Group>
        {listedHere !== null && <Text size="sm" role="status">{t("add.already", { name: listedHere.name })}</Text>}
        {/* One height while folders load and change, so the dialog and its buttons stay where they are. */}
        <Box h="50dvh">
          <QueryState
            isPending={folders.isPending}
            error={folders.error}
            hasData={folders.data !== undefined}
            onRetry={() => void folders.refetch()}
            {...(errorCodeOf(folders.error) === ERROR_CODES.invalidRequest ? { failureMessage: t("add.unreadable") } : {})}
          >
            {listing !== undefined && (
              <ScrollArea h="100%">
                <Stack gap={6} pe="md">
                  {listing.entries.length === 0 && (
                    <Text size="sm" c="dimmed">
                      {t("add.empty")}
                    </Text>
                  )}
                  {listing.entries.map((entry) => (
                    <FolderRow
                      key={entry.path}
                      entry={entry}
                      listed={listedAs(entry)}
                      onOpen={() => { go(entry.path); }}
                      onAdd={() => void addFolder(entry.path)}
                      onOpenProject={open}
                    />
                  ))}
                </Stack>
              </ScrollArea>
            )}
          </QueryState>
        </Box>
        {standing !== null && <AnsweredBy standing={standing} busy={busy} onOpen={() => void openStanding(standing)} onAddOwn={() => void addFolder(standing.folder, true)} />}
        {error !== null && <StateView state={{ kind: "failed", message: error }} />}
      </Stack>
    </Dialog>
  );
};
