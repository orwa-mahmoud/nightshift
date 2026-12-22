import { ERROR_CODES } from "@contracts/api";
import type { FolderEntry } from "@contracts/projects";
import { ActionIcon, Badge, Box, Button, Group, ScrollArea, Stack, Text, TextInput, Tooltip, UnstyledButton } from "@mantine/core";
import { IconArrowUp, IconFolder, IconHome } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { errorCodeOf } from "../api/client";
import { Dialog } from "../ui/Dialog";
import { QueryState } from "../ui/QueryState";
import { StateView } from "../ui/StateView";
import { useFolders } from "./use-folders";

const FolderRow = ({ entry, onOpen, onPick }: Readonly<{ entry: FolderEntry; onOpen: () => void; onPick: () => void }>) => {
  const { t } = useTranslation();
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
              {t("folders.hasNightshift")}
            </Badge>
          )}
        </Group>
      </UnstyledButton>
      <Button size="compact-xs" variant="light" onClick={onPick}>
        {t("folders.pick")}
      </Button>
    </Group>
  );
};

interface Props {
  readonly opened: boolean;
  /** What the folder is for. */
  readonly title: string;
  /** The folder listed first; the person's home when it is left out. */
  readonly start?: string | undefined;
  /** Why the folder just picked was not taken. */
  readonly error: string | null;
  readonly onClose: () => void;
  /** Takes the path of the folder picked: a listed one in full, or the words in the path box. */
  readonly onPick: (path: string) => void;
}

/**
 * Picks a folder the server lists, or one whose path is pasted. A browser cannot hand over a real
 * path, so the server reads the folders.
 */
export const FolderDialog = ({ opened, title, start, error, onClose, onPick }: Props) => {
  const { t } = useTranslation();
  const [path, setPath] = useState<string | null>(start ?? null);
  // What the person wrote in the path box; until they write, it shows the folder listed.
  const [typed, setTyped] = useState<string | null>(null);
  const folders = useFolders(path, opened);
  const listing = folders.data;
  const written = typed ?? listing?.path ?? "";
  const go = (folder: string | null) => {
    setTyped(null);
    setPath(folder);
  };
  return (
    <Dialog opened={opened} onClose={onClose} size="lg" title={title}>
      <Stack gap="sm">
        <Group gap="xs" align="flex-end" wrap="nowrap">
          <TextInput
            style={{ flex: 1 }}
            label={t("folders.path")}
            description={t("folders.pathHint")}
            value={written}
            onChange={(event) => { setTyped(event.currentTarget.value); }}
            onKeyDown={(event) => { if (event.key === "Enter") setPath(written); }}
            dir="ltr"
          />
          <Button variant="default" onClick={() => { setPath(written); }}>
            {t("folders.go")}
          </Button>
        </Group>
        <Group gap="xs">
          <Tooltip label={t("folders.home")}>
            <ActionIcon variant="subtle" aria-label={t("folders.home")} onClick={() => { go(listing?.home ?? null); }}>
              <IconHome size={16} />
            </ActionIcon>
          </Tooltip>
          <Tooltip label={t("folders.up")}>
            <ActionIcon variant="subtle" aria-label={t("folders.up")} disabled={listing?.parent == null} onClick={() => { go(listing?.parent ?? null); }}>
              <IconArrowUp size={16} />
            </ActionIcon>
          </Tooltip>
          {/* The folder the box names, opened below or not. */}
          <Button size="xs" ml="auto" disabled={written.trim() === ""} onClick={() => { onPick(written.trim()); }}>
            {t("folders.here")}
          </Button>
        </Group>
        {/* One height while folders load and change, so the dialog and its buttons stay where they are. */}
        <Box h="50dvh">
          <QueryState
            isPending={folders.isPending}
            error={folders.error}
            hasData={folders.data !== undefined}
            onRetry={() => void folders.refetch()}
            {...(errorCodeOf(folders.error) === ERROR_CODES.invalidRequest ? { failureMessage: t("folders.unreadable") } : {})}
          >
            {listing !== undefined && (
              <ScrollArea h="100%">
                <Stack gap={6} pe="md">
                  {listing.entries.length === 0 && (
                    <Text size="sm" c="dimmed">
                      {t("folders.empty")}
                    </Text>
                  )}
                  {listing.entries.map((entry) => (
                    <FolderRow key={entry.path} entry={entry} onOpen={() => { go(entry.path); }} onPick={() => { onPick(entry.path); }} />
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
