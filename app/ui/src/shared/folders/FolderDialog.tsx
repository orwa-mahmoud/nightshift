import { ERROR_CODES } from "@contracts/api";
import type { FolderEntry, FolderListing } from "@contracts/projects";
import { CHECK_AFTER_MS } from "@core/constants";
import { ActionIcon, Badge, Box, Button, Group, ScrollArea, Stack, Text, TextInput, Tooltip, UnstyledButton } from "@mantine/core";
import { useDebouncedValue } from "@mantine/hooks";
import { IconArrowUp, IconFile, IconFolder, IconHome } from "@tabler/icons-react";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { errorCodeOf } from "../api/client";
import { isComposing } from "../hooks/composing";
import { WholePath } from "../projects/WholePath";
import { Dialog } from "../ui/Dialog";
import { QueryState } from "../ui/QueryState";
import { StateView } from "../ui/StateView";
import { useFolders } from "./use-folders";

const isUnreadable = (error: unknown): boolean => errorCodeOf(error) === ERROR_CODES.invalidRequest;

/** What a folder that cannot be picked again is offered as instead. */
export interface Taken {
  /** Beside its name in the list. */
  readonly badge: string;
  /** Why it is not picked, when it is the folder the path box names. */
  readonly says: string;
  /** The button in the place of the one that picks it, and what a screen reader calls it. */
  readonly button: string;
  readonly label: string;
  readonly onPress: () => void;
}

/** The button of one line, by what a screen reader calls it. */
interface LineButton {
  readonly text: string;
  readonly label: string;
  readonly onPress: () => void;
}

/** One line of the list: what it is, and its button. */
const Line = ({ children, button, testId }: Readonly<{ children: ReactNode; button: LineButton | null; testId: string }>) => (
  <Group justify="space-between" wrap="nowrap" gap="xs" data-testid={testId}>
    {children}
    {button !== null && (
      <Button size="compact-xs" variant="light" style={{ flex: "none" }} aria-label={button.label} onClick={button.onPress}>
        {button.text}
      </Button>
    )}
  </Group>
);

const FolderRow = ({ entry, badge, button, onOpen }: Readonly<{ entry: FolderEntry; badge: string | null; button: LineButton | null; onOpen: () => void }>) => (
  <Line button={button} testId="folder-row">
    <UnstyledButton onClick={onOpen} style={{ flex: 1, minWidth: 0 }}>
      <Group gap="xs" wrap="nowrap">
        <IconFolder size={16} style={{ flex: "none" }} />
        <Text size="sm" truncate>
          <bdi dir="ltr">{entry.name}</bdi>
        </Text>
        {badge !== null && (
          <Badge size="xs" variant="light" color="teal" style={{ flex: "none" }}>
            {badge}
          </Badge>
        )}
      </Group>
    </UnstyledButton>
  </Line>
);

/** What a folder is offered as instead of being picked; null for one that can be. */
type TakenAs = (folder: Pick<FolderEntry, "path" | "projectId">) => Taken | null;

/** What a folder holds: its folders, each to open or pick, and the files that can be picked. */
const Listing = ({ listing, files, takenAs, pickButton, onOpen }: Readonly<{ listing: FolderListing; files: boolean; takenAs: TakenAs | undefined; pickButton: (name: string, path: string) => LineButton; onOpen: (path: string) => void }>) => {
  const { t } = useTranslation();
  const isEmpty = listing.entries.length + (listing.files?.length ?? 0) === 0;
  return (
    <ScrollArea h="100%">
      <Stack gap={6} pe="md">
        {isEmpty && (
          <Text size="sm" c="dimmed">
            {t(files ? "folders.nothing" : "folders.empty")}
          </Text>
        )}
        {listing.entries.map((entry) => {
          const already = takenAs?.(entry) ?? null;
          const instead = already === null ? pickButton(entry.name, entry.path) : { text: already.button, label: already.label, onPress: already.onPress };
          return (
            <FolderRow
              key={entry.path}
              entry={entry}
              badge={already?.badge ?? (entry.hasNightshift ? t("folders.hasNightshift") : null)}
              button={files ? null : instead}
              onOpen={() => { onOpen(entry.path); }}
            />
          );
        })}
        {listing.files?.map((file) => (
          <Line key={file.path} button={pickButton(file.name, file.path)} testId="file-row">
            <Group gap="xs" wrap="nowrap" style={{ flex: 1, minWidth: 0 }}>
              <IconFile size={16} style={{ flex: "none" }} />
              <Text size="sm" truncate>
                <bdi dir="ltr">{file.name}</bdi>
              </Text>
            </Group>
          </Line>
        ))}
      </Stack>
    </ScrollArea>
  );
};

/** The folder a person typed, looked for before anything is pressed: what it holds once it is found, and what is wrong with it. */
const useTypedFolder = (typed: string | null, isOn: boolean, listed: string | null) => {
  const { t } = useTranslation();
  const [settled] = useDebouncedValue(typed, CHECK_AFTER_MS);
  const isLookedFor = isOn && settled !== null && settled === typed && settled.trim() !== "" && settled !== listed;
  const { data, error } = useFolders(settled, isLookedFor);
  if (!isLookedFor) return { listing: undefined, problem: null };
  return { listing: data, problem: isUnreadable(error) ? t("folders.unreadable") : null };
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
  /** The one just picked is being taken. */
  readonly busy?: boolean;
  readonly takenAs?: TakenAs;
  /** What there is to say of the one just picked. */
  readonly children?: ReactNode;
  /** The person went to another folder or typed another path, so what was said of the last one no longer holds. */
  readonly onChange?: () => void;
  readonly onClose: () => void;
  /** Takes the path picked, a listed one in full or the words in the path box, and the person's home once it is known. */
  readonly onPick: (path: string, home: string | undefined) => void;
}

/**
 * Picks a folder the server lists, or a file in one, or one whose path is pasted. A browser cannot
 * hand over a real path, so the server reads the folders.
 */
export const FolderDialog = ({ opened, title, start, files = false, error, busy = false, takenAs, children, onChange, onClose, onPick }: Props) => {
  const { t } = useTranslation();
  // The folder the person went to; until they go anywhere, the one the dialog starts at.
  const [path, setPath] = useState<string | null>(null);
  // What the person wrote in the path box; until they write, it shows the folder listed.
  const [typed, setTyped] = useState<string | null>(null);
  const [wasOpened, setWasOpened] = useState(opened);
  if (wasOpened !== opened) {
    // Opened again, the box shows the folder listed, not the one typed the last time.
    setWasOpened(opened);
    if (opened) setTyped(null);
  }
  const listed = path ?? start ?? null;
  const folders = useFolders(listed, opened, files);
  const listing = folders.data;
  const written = typed ?? listing?.path ?? "";
  // A typed folder is looked for before anything is pressed; the one listed below says there how it stands. A file is only found by its folder.
  const { listing: typedListing, problem } = useTypedFolder(typed, opened && !files, listed);
  const isListedBelow = typed === null || typed === listed;
  const cannotPick = files ? typed === null : problem !== null || (isListedBelow && isUnreadable(folders.error));
  const named = isListedBelow ? listing : typedListing;
  const taken = named === undefined ? null : (takenAs?.(named) ?? null);
  const pick = (picked: string) => { onPick(picked, listing?.home); };
  const pickButton = (name: string, picked: string): LineButton => ({ text: t("folders.pick"), label: t("folders.pickNamed", { name }), onPress: () => { pick(picked); } });
  const go = (folder: string | null) => {
    onChange?.();
    setTyped(null);
    setPath(folder);
  };
  /** Lists the folder the box names; the one listed already is read again, for what was made in it since. */
  const show = () => {
    if (written === listed) void folders.refetch();
    else setPath(written);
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
            onChange={(event) => {
              onChange?.();
              setTyped(event.currentTarget.value);
            }}
            onKeyDown={(event) => { if (event.key === "Enter" && !isComposing(event.nativeEvent)) show(); }}
            error={problem}
            data-autofocus
            dir="ltr"
          />
          <Button variant="default" onClick={show}>
            {t("folders.go")}
          </Button>
        </Group>
        {typedListing !== undefined && <WholePath path={typedListing.path} />}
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
          {/* What the box names, listed below or not. A file's path is there only once it is written. */}
          {taken === null ? (
            <Button size="xs" ms="auto" loading={busy} disabled={written.trim() === "" || cannotPick} onClick={() => { pick(written.trim()); }}>
              {t(files ? "folders.hereFile" : "folders.here")}
            </Button>
          ) : (
            <Button size="xs" ms="auto" onClick={taken.onPress}>
              {taken.button}
            </Button>
          )}
        </Group>
        {taken !== null && <Text size="sm" role="status">{taken.says}</Text>}
        {/* One height while folders load and change, so the dialog and its buttons stay where they are. */}
        <Box h="50dvh">
          <QueryState
            isPending={folders.isPending}
            error={folders.error}
            hasData={folders.data !== undefined}
            onRetry={() => void folders.refetch()}
            {...(isUnreadable(folders.error) ? { failureMessage: t("folders.unreadable") } : {})}
          >
            {listing !== undefined && <Listing listing={listing} files={files} takenAs={takenAs} pickButton={pickButton} onOpen={go} />}
          </QueryState>
        </Box>
        {children}
        {error !== null && <StateView state={{ kind: "failed", message: error }} />}
      </Stack>
    </Dialog>
  );
};
