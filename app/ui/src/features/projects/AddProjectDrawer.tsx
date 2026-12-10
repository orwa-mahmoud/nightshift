import type { FolderEntry, ProjectSummary } from "@contracts/projects";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Badge, Button, Drawer, Group, ScrollArea, Stack, Text, TextInput, Tooltip, UnstyledButton } from "@mantine/core";
import { ApiError } from "@shared/api/client";
import { clickCall, useCatalog } from "@shared/catalog/context";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { IconArrowUp, IconFolder, IconHome } from "@tabler/icons-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { useFolders } from "./api";
import { useReceiptProblem } from "@shared/catalog/receipt-problem";

const useFailure = () => {
  const { t } = useTranslation();
  return (cause: unknown) => (cause instanceof ApiError ? t(`errors.${cause.code}`) : String(cause));
};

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
      <Button size="compact-xs" variant="light" onClick={onAdd}>
        {t("add.pick")}
      </Button>
    </Group>
  );
};

/**
 * Picks a folder the server lists, from home or a pasted path, and adds it through the catalog. A
 * browser cannot hand over a real path, so the server reads the folders.
 */
export const AddProjectDrawer = ({ opened, onClose, onAdded }: Readonly<{ opened: boolean; onClose: () => void; onAdded: (project: ProjectSummary) => void }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const catalog = useCatalog();
  const problemOf = useReceiptProblem();
  const failure = useFailure();
  const [path, setPath] = useState<string | null>(null);
  const [typed, setTyped] = useState("");
  const [error, setError] = useState<string | null>(null);
  const folders = useFolders(path, opened);
  const listing = folders.data;

  useEffect(() => {
    if (listing !== undefined) setTyped(listing.path);
  }, [listing?.path]);

  const add = (folder: string) => {
    setError(null);
    catalog.execute(clickCall("project.add", { path: folder })).then(
      (receipt) => {
        if (receipt.status !== "executed") {
          setError(problemOf(receipt));
          return;
        }
        const project = (receipt.result as { project?: ProjectSummary } | undefined)?.project;
        if (project !== undefined) onAdded(project);
        onClose();
      },
      (cause: unknown) => { setError(failure(cause)); },
    );
  };

  return (
    <Drawer opened={opened} onClose={onClose} position="right" size="lg" title={t("add.title")}>
      <Stack gap="sm">
        <Group gap="xs" align="flex-end" wrap="nowrap">
          <TextInput
            style={{ flex: 1 }}
            label={t("add.path")}
            description={t("add.pathHint")}
            value={typed}
            onChange={(event) => { setTyped(event.currentTarget.value); }}
            onKeyDown={(event) => { if (event.key === "Enter") setPath(typed); }}
            dir="ltr"
          />
          <Button variant="default" onClick={() => { setPath(typed); }}>
            {t("add.go")}
          </Button>
        </Group>
        <Group gap="xs">
          <Tooltip label={t("add.home")}>
            <ActionIcon variant="subtle" aria-label={t("add.home")} onClick={() => { setPath(listing?.home ?? null); }}>
              <IconHome size={16} />
            </ActionIcon>
          </Tooltip>
          <Tooltip label={t("add.up")}>
            <ActionIcon variant="subtle" aria-label={t("add.up")} disabled={listing?.parent == null} onClick={() => { setPath(listing?.parent ?? null); }}>
              <IconArrowUp size={16} />
            </ActionIcon>
          </Tooltip>
          <Button size="xs" ml="auto" disabled={listing === undefined} onClick={() => { if (listing !== undefined) add(listing.path); }}>
            {t("add.here")}
          </Button>
        </Group>
        <QueryState isPending={folders.isPending} error={folders.error} hasData={folders.data !== undefined} onRetry={() => void folders.refetch()}>
          {listing !== undefined && (
            <ScrollArea.Autosize mah="60vh">
              <Stack gap={6}>
                {listing.entries.length === 0 && (
                  <Text size="sm" c="dimmed">
                    {t("add.empty")}
                  </Text>
                )}
                {listing.entries.map((entry) => (
                  <FolderRow key={entry.path} entry={entry} onOpen={() => { setPath(entry.path); }} onAdd={() => { add(entry.path); }} />
                ))}
                {listing.cut && (
                  <Text size="xs" c="dimmed">
                    {t("add.cut")}
                  </Text>
                )}
              </Stack>
            </ScrollArea.Autosize>
          )}
        </QueryState>
        {error !== null && <StateView state={{ kind: "failed", message: error }} />}
      </Stack>
    </Drawer>
  );
};
