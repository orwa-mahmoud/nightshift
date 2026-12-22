import { ERROR_CODES } from "@contracts/api";
import type { FolderEntry, ProjectSummary } from "@contracts/projects";
import { CHECK_AFTER_MS, NAMESPACES } from "@core/constants";
import { ActionIcon, Badge, Box, Button, Group, ScrollArea, Stack, Text, TextInput, Tooltip, UnstyledButton } from "@mantine/core";
import { Dialog } from "@shared/ui/Dialog";
import { errorCodeOf } from "@shared/api/client";
import { reportUnexplained, useFailureText } from "@shared/api/failure";
import { clickCall, useCatalog } from "@shared/catalog/context";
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

const FolderRow = ({ entry, onOpen, onAdd }: Readonly<{ entry: FolderEntry; onOpen: () => void; onAdd: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  return (
    <Group justify="space-between" wrap="nowrap" gap="xs" data-testid="folder-row">
      <UnstyledButton onClick={onOpen} style={{ flex: 1, minWidth: 0 }}>
        <Group gap="xs" wrap="nowrap">
          <IconFolder size={16} />
          <Text size="sm" truncate>
            {entry.name}
          </Text>
          {entry.hasNightshift && (
            <Badge size="xs" variant="light" color="teal">
              {t("add.hasNightshift")}
            </Badge>
          )}
        </Group>
      </UnstyledButton>
      <Button size="compact-xs" variant="light" aria-label={t("add.pickNamed", { name: entry.name })} onClick={onAdd}>
        {t("add.pick")}
      </Button>
    </Group>
  );
};

/**
 * Picks a folder the server lists, from home or a pasted path, and adds it through the catalog. A
 * browser cannot hand over a real path, so the server reads the folders.
 */
export const AddProjectDialog = ({ opened, onClose, onAdded }: Readonly<{ opened: boolean; onClose: () => void; onAdded: (project: ProjectSummary) => void }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const catalog = useCatalog();
  const problemOf = useReceiptProblem();
  const failure = useFailureText();
  const [path, setPath] = useState<string | null>(null);
  // What the person wrote in the path box; until they write, it shows the folder listed.
  const [typed, setTyped] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const folders = useFolders(path, opened);
  const listing = folders.data;
  const written = typed ?? listing?.path ?? "";
  // A typed folder is looked for before anything is pressed; the one opened below says there how it stands.
  const [settled] = useDebouncedValue(typed, CHECK_AFTER_MS);
  const isLookedFor = settled !== null && settled === typed && settled.trim() !== "" && settled !== path;
  const typedFolder = useFolders(settled, opened && isLookedFor);
  const problem = isLookedFor && errorCodeOf(typedFolder.error) === ERROR_CODES.invalidRequest ? t("add.unreadable") : null;
  const go = (folder: string | null) => {
    setTyped(null);
    setPath(folder);
  };

  const add = (folder: string) => {
    setError(null);
    setBusy(true);
    void catalog.execute(clickCall("project.add", { path: folder })).then(
      (receipt) => {
        if (receipt.status !== RECEIPT_STATUSES.executed) {
          setError(receipt.code === ERROR_CODES.invalidRequest ? t("add.unreadable") : problemOf(receipt));
          return;
        }
        const project = (receipt.result as { project?: ProjectSummary } | undefined)?.project;
        if (project !== undefined) onAdded(project);
        setTyped(null);
        onClose();
      },
      (cause: unknown) => {
        reportUnexplained(cause, "project.add");
        setError(failure(cause));
      },
    ).finally(() => { setBusy(false); });
  };
  const close = () => {
    setError(null);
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
            onChange={(event) => { setTyped(event.currentTarget.value); }}
            onKeyDown={(event) => { if (event.key === "Enter") setPath(written); }}
            error={problem}
            data-autofocus
            dir="ltr"
          />
          <Button variant="default" onClick={() => { setPath(written); }}>
            {t("add.go")}
          </Button>
        </Group>
        {problem === null && isLookedFor && typedFolder.data !== undefined && <WholePath path={typedFolder.data.path} />}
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
          <Button size="xs" ml="auto" loading={busy} disabled={written.trim() === "" || problem !== null} onClick={() => { add(written.trim()); }}>
            {t("add.here")}
          </Button>
        </Group>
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
                    <FolderRow key={entry.path} entry={entry} onOpen={() => { go(entry.path); }} onAdd={() => { add(entry.path); }} />
                  ))}
                </Stack>
              </ScrollArea>
            )}
          </QueryState>
        </Box>
        {error !== null && <StateView state={{ kind: "failed", message: error }} />}
      </Stack>
    </Dialog>
  );
};
