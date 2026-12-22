import { ERROR_CODES } from "@contracts/api";
import type { FolderEntry } from "@contracts/projects";
import { ActionIcon, Badge, Box, Button, Group, ScrollArea, Stack, Text, TextInput, Tooltip, UnstyledButton } from "@mantine/core";
import { IconArrowUp, IconFile, IconFolder, IconHome } from "@tabler/icons-react";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { errorCodeOf } from "../api/client";
import { Dialog } from "../ui/Dialog";
import { QueryState } from "../ui/QueryState";
import { StateView } from "../ui/StateView";
import { useFolders } from "./use-folders";

/** One line of the list: what it is, and the button that takes it when it can be picked. */
const PickRow = ({ children, onPick, testId }: Readonly<{ children: ReactNode; onPick: (() => void) | null; testId: string }>) => {
  const { t } = useTranslation();
  return (
    <Group justify="space-between" wrap="nowrap" gap="xs" data-testid={testId}>
      {children}
      {onPick !== null && (
        <Button size="compact-xs" variant="light" onClick={onPick}>
          {t("folders.pick")}
        </Button>
      )}
    </Group>
  );
};

const FolderRow = ({ entry, onOpen, onPick }: Readonly<{ entry: FolderEntry; onOpen: () => void; onPick: (() => void) | null }>) => {
  const { t } = useTranslation();
  return (
    <PickRow onPick={onPick} testId="folder-row">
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
    </PickRow>
  );
};

interface Props {
  readonly opened: boolean;
  /** What the folder or the file is for. */
  readonly title: string;
  /** The folder listed first; the person's home when it is left out. */
  readonly start?: string | undefined;
  /** Whether a file is picked: folders are then only opened, and hidden ones are listed too. */
  readonly files?: boolean;
  /** Why the one just picked was not taken. */
  readonly error: string | null;
  readonly onClose: () => void;
  /** Takes the path picked, a listed one in full or the words in the path box, and the person's home once it is known. */
  readonly onPick: (path: string, home: string | undefined) => void;
}

/**
 * Picks a folder the server lists, or a file in one, or one whose path is pasted. A browser cannot
 * hand over a real path, so the server reads the folders.
 */
export const FolderDialog = ({ opened, title, start, files = false, error, onClose, onPick }: Props) => {
  const { t } = useTranslation();
  // The folder the person went to; until they go anywhere, the one the dialog starts at.
  const [path, setPath] = useState<string | null>(null);
  // What the person wrote in the path box; until they write, it shows the folder listed.
  const [typed, setTyped] = useState<string | null>(null);
  const folders = useFolders(path ?? start ?? null, opened, files);
  const listing = folders.data;
  const written = typed ?? listing?.path ?? "";
  const pick = (picked: string) => { onPick(picked, listing?.home); };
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
            label={t(files ? "folders.file" : "folders.path")}
            description={t(files ? "folders.fileHint" : "folders.pathHint")}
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
          {/* What the box names, opened below or not. A file's path is there only once it is written. */}
          <Button size="xs" ml="auto" disabled={written.trim() === "" || (files && typed === null)} onClick={() => { pick(written.trim()); }}>
            {t(files ? "folders.hereFile" : "folders.here")}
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
                  {listing.entries.length + (listing.files?.length ?? 0) === 0 && (
                    <Text size="sm" c="dimmed">
                      {t(files ? "folders.nothing" : "folders.empty")}
                    </Text>
                  )}
                  {listing.entries.map((entry) => (
                    <FolderRow key={entry.path} entry={entry} onOpen={() => { go(entry.path); }} onPick={files ? null : () => { pick(entry.path); }} />
                  ))}
                  {listing.files?.map((file) => (
                    <PickRow key={file.path} onPick={() => { pick(file.path); }} testId="file-row">
                      <Group gap="xs" wrap="nowrap" style={{ flex: 1, minWidth: 0 }}>
                        <IconFile size={16} />
                        <Text size="sm" truncate>
                          {file.name}
                        </Text>
                      </Group>
                    </PickRow>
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
