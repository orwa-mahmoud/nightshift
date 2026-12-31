import { ACTION_KINDS } from "@contracts/catalog";
import { STORAGE_COLOURS, STORAGE_STANDING, STORAGE_STATES, type BuildCleared, type Freed, type LeftWorktree, type ProjectStorage, type StorageGives, type StorageParts } from "@contracts/health";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { isoOf } from "@core/time";
import { Alert, Anchor, Badge, Button, ColorSwatch, Group, Progress, SimpleGrid, Stack, Text } from "@mantine/core";
import { enumOf, projectIdField, requiredTextArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useClicksOn } from "@shared/catalog/use-clicks-on";
import { givenBack, sumFreed } from "@shared/freed";
import { useFormat } from "@shared/format";
import { projectTabPath } from "@shared/project-tabs";
import { ConfirmDialog } from "@shared/ui/ConfirmButton";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { IconArchive, IconEraser, IconTrash } from "@tabler/icons-react";
import { useQueryClient } from "@tanstack/react-query";
import { type ReactNode, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { useProjectStorage } from "@shared/projects/use-project-storage";
import { useLeftWorktrees } from "@shared/worktrees/api";
import { REMOVE_WORKTREE_KEY, removalOf } from "@shared/worktrees/use-remove-worktree";
import { WhatWouldGo } from "@shared/worktrees/WorktreeList";
import { Folded } from "@shared/ui/Folded";
import { PROJECT_SETTINGS, useRuleSettings } from "@shared/settings/rules";
import { ListRow, WrappedPath } from "@shared/ui/listed";
import { clearBuild } from "./api";
import classes from "./health.module.css";
import { LeftWorktrees } from "./LeftWorktrees";
import { roomByShift, type ShiftRoom } from "./shift-room";

const CLEAR_KEY = "health.clear-build";

const COLOUR_OF = {
  [STORAGE_COLOURS.none]: "gray",
  [STORAGE_COLOURS.warn]: "yellow",
  [STORAGE_COLOURS.alert]: "red",
} as const;

/** How many shifts are shown before the rest wait behind a press. */
const SHOWN_SHIFTS = 6;
const WHOLE = 100;
const ICON = 14;

/** The colour in words, never colour alone. */
const ColourWords = ({ storage }: Readonly<{ storage: ProjectStorage }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  if (storage.colour === STORAGE_COLOURS.none) return <Text size="sm">{t("storage.under")}</Text>;
  return (
    <Badge color={COLOUR_OF[storage.colour]} variant="light" tt="none">
      {t(`storage.colour.${storage.colour}`)}
    </Badge>
  );
};

/** The parts of the total, what can go first, each with its colour in the bar. */
const PART_COLOURS = { build: "yellow", worktrees: "blue", logs: "grape", records: "teal" } as const satisfies Record<keyof StorageParts, string>;
const PARTS = ["build", "worktrees", "logs", "records"] as const satisfies readonly (keyof StorageParts)[];

/** What each part is, how much of the total it takes, and whether it can go. */
const PartsView = ({ projectId, parts, bytes }: Readonly<{ projectId: string; parts: StorageParts; bytes: number }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const format = useFormat();
  return (
    <>
      <Progress.Root size="lg" radius="xl" aria-hidden>
        {PARTS.map((part) => <Progress.Section key={part} value={bytes === 0 ? 0 : (parts[part] / bytes) * WHOLE} color={PART_COLOURS[part]} />)}
      </Progress.Root>
      <SimpleGrid cols={{ base: 1, xs: 2, md: 4 }} spacing="md" data-testid="storage-parts">
        {PARTS.map((part) => (
          <Stack key={part} gap={2}>
            <Group gap={6} wrap="nowrap">
              <ColorSwatch size={10} color={`var(--mantine-color-${PART_COLOURS[part]}-filled)`} withShadow={false} />
              <Text size="sm" fw={500}>{t(`storage.parts.${part}`)}</Text>
              <Text size="sm">{format.bytes(parts[part])}</Text>
            </Group>
            <Text size="xs" c="dimmed">
              {t(`storage.partsSay.${part}`)}{" "}
              {part === "logs" && parts.logs > 0 && <Anchor component={Link} to={projectTabPath(projectId, "archive")} inherit>{t("storage.logsLink")}</Anchor>}
            </Text>
          </Stack>
        ))}
      </SimpleGrid>
    </>
  );
};

/** How much room the project's Nightshift folder takes, how much of it can go, and what it is made of. */
export const StorageOverview = ({ projectId, freeable }: Readonly<{ projectId: string; /** What can be freed now. */ freeable: Freed }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const format = useFormat();
  const read = useProjectStorage(projectId);
  const storage = read.data;
  return (
    <Section title={t("storage.title")}>
      <Stack gap="sm" data-testid="storage">
        <QueryState isPending={read.isPending} error={read.error} hasData={storage !== undefined} onRetry={() => void read.refetch()}>
          {storage?.state === STORAGE_STATES.failed && <Alert color="orange" variant="light" role="status">{t("storage.unread")}</Alert>}
          {storage?.state === STORAGE_STATES.unmeasured && <Text size="sm" role="status">{t("storage.measuring")}</Text>}
          {storage?.state === STORAGE_STATES.measured && storage.bytes !== null && (
            <>
              <Group gap="sm" align="baseline">
                <Text size="xl" fw={600} data-testid="storage-total">{format.bytes(storage.bytes)}</Text>
                <ColourWords storage={storage} />
                {freeable.most > 0 && <Text size="sm" fw={500}>{t("storage.freeable", { size: format.freed(freeable) })}</Text>}
              </Group>
              {storage.parts !== null && <PartsView projectId={projectId} parts={storage.parts} bytes={storage.bytes} />}
              <Text size="xs" c="dimmed">
                {storage.at !== null && t("storage.measured", { when: format.dateTime(isoOf(storage.at)) })}{" "}
                {storage.due && <output>{t("storage.again")}</output>}
              </Text>
            </>
          )}
        </QueryState>
      </Stack>
    </Section>
  );
};

/** One thing a person can do: its button, the room it frees, and what goes and what stays. */
const Deed = ({ button, frees, says }: Readonly<{ button: ReactNode; /** Said beside the button; null while it cannot be known. */ frees: string | null; says: ReactNode }>) => (
  <Stack gap={4}>
    <Group gap="xs" wrap="wrap">
      {button}
      {frees !== null && <Text size="sm" fw={500}>{frees}</Text>}
    </Group>
    <Text size="xs" c="dimmed" component="div">{says}</Text>
  </Stack>
);

/** What archiving a finished shift does to its worktrees: which go, and which stay or are asked about, and why. */
const ArchiveSays = ({ room, keepsFolders }: Readonly<{ room: ShiftRoom; keepsFolders: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const format = useFormat();
  const sizeOf = ({ bytes }: LeftWorktree): string => (bytes === null ? "" : ` (${format.bytes(bytes)})`);
  return (
    <Stack gap={2}>
      <span>{t("storage.archiveSays")}</span>
      {keepsFolders && <span>{t("storage.archiveKeeps")}</span>}
      {!keepsFolders && room.staying.map((worktree) => (
        <span key={worktree.path}>{t("storage.archiveAsks", { size: sizeOf(worktree), why: worktree.stays === null ? "" : t(`worktrees.stays.${worktree.stays}`) })}</span>
      ))}
    </Stack>
  );
};

/** One shift whose worktrees take room: how much, and each thing that gives some of it back. */
const ShiftCard = ({ room, archivable, leaves, keepsFolders, deeds, archiving, onArchive, onClear, onRemove, freedBy }: Readonly<{
  room: ShiftRoom;
  archivable: boolean;
  /** What archiving frees, in words; null when the worktrees could not be read. */
  leaves: string | null;
  keepsFolders: boolean;
  /** How the clears and removals of its own worktrees stand. */
  deeds: RoomDeeds;
  /** How the archiving of this shift stands. */
  archiving: ReactNode;
  onArchive: () => void;
  onClear: () => void;
  onRemove: (worktree: LeftWorktree) => void;
  freedBy: (worktree: LeftWorktree) => Freed;
}>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const freesText = useFreesText();
  const format = useFormat();
  const isKnown = room.standing !== STORAGE_STANDING.noShift;
  const title = isKnown ? room.title : t("storage.standing.noShift");
  return (
    <ListRow testId="storage-shift">
      <Stack gap="sm">
        <Group justify="space-between" wrap="nowrap" align="flex-start" gap="sm">
          <Stack gap={4} miw={0}>
            <Text size="sm" fw={600} style={{ overflowWrap: "anywhere" }}><bdi>{title}</bdi></Text>
            <Group gap="xs">
              {isKnown && <Badge size="sm" variant="light" color="gray" tt="none">{t(`storage.standing.${room.standing}`)}</Badge>}
              <Text size="xs" c="dimmed">{t("storage.folders", { count: room.paths.length })}</Text>
            </Group>
          </Stack>
          <Text fw={600} style={{ flex: "none" }}>{format.bytes(room.bytes)}</Text>
        </Group>
        {room.clearable.length > 0 && (
          <Deed
            button={<Button size="compact-sm" variant="light" leftSection={<IconEraser size={ICON} />} loading={deeds.clears} aria-label={t("storage.clearOf", { shift: title })} onClick={onClear}>{t("storage.clear")}</Button>}
            frees={freesText(room.cleared)}
            says={t("storage.clearSays")}
          />
        )}
        {archivable && (
          <Deed
            button={<Button size="compact-sm" variant="light" leftSection={<IconArchive size={ICON} />} aria-label={t("storage.archiveOf", { shift: title })} onClick={onArchive}>{t("storage.archive")}</Button>}
            frees={leaves}
            says={<ArchiveSays room={room} keepsFolders={keepsFolders} />}
          />
        )}
        {room.removable.map((worktree) => (
          <Deed
            key={worktree.path}
            button={<Button size="compact-sm" variant="light" color="red" leftSection={<IconTrash size={ICON} />} loading={deeds.removes.has(worktree.path)} aria-label={t("storage.removeOf", { folder: worktree.path })} onClick={() => { onRemove(worktree); }}>{t("storage.remove")}</Button>}
            frees={freesText(freedBy(worktree))}
            says={worktree.stays === null ? t("storage.removeSays") : t(`worktrees.stays.${worktree.stays}`)}
          />
        ))}
        {archiving}
        {deeds.done.length > 0 && <ClearedView done={deeds.done} />}
        {deeds.errors.map((message) => <StateView key={message} state={{ kind: "failed", message }} />)}
        {(room.standing === STORAGE_STANDING.atWork || room.standing === STORAGE_STANDING.open || room.standing === STORAGE_STANDING.noShift) && <Text size="xs" c="dimmed">{t(`storage.${room.standing}`)}</Text>}
      </Stack>
    </ListRow>
  );
};

const Paths = ({ title, paths }: Readonly<{ title: string; paths: readonly string[] }>) =>
  paths.length === 0 ? null : (
    <Stack gap={2}>
      <Text size="sm">{title}</Text>
      {paths.map((path) => <WrappedPath key={path} path={path} />)}
    </Stack>
  );

/** What clearing the worktrees of a shift did: the room it gave back, what stayed, and why nothing went where nothing did. */
const ClearedView = ({ done }: Readonly<{ done: readonly BuildCleared[] }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const format = useFormat();
  const ran = done.filter(({ stays }) => stays === null);
  const failed = done.flatMap((each) => each.failed);
  const nothing = ran.length === 0;
  const clearedWords = (all: readonly BuildCleared[]): string =>
    all.every(({ removed }) => removed === 0) ? t("storage.clearedBefore") : t("storage.cleared", { size: format.freed(sumFreed(all.map(({ freed }) => freed))) });
  const reasons = [...new Set(done.flatMap(({ stays }) => (stays === null ? [] : [stays])))];
  return (
    <Alert color={reasons.length === 0 && failed.length === 0 ? "teal" : "orange"} variant="light" role="status" data-testid="build-cleared">
      <Stack gap="xs">
        <Text size="sm">
          {nothing ? [t("storage.nothing"), ...reasons.map((stays) => t(`worktrees.stays.${stays}`))].join(" ") : clearedWords(ran)}
        </Text>
        {!nothing && reasons.map((stays) => <Text key={stays} size="sm">{t("storage.oneStayed", { why: t(`worktrees.stays.${stays}`) })}</Text>)}
        <Paths title={t("storage.stayed")} paths={done.flatMap((each) => each.kept)} />
        <Paths title={t("storage.failed")} paths={failed} />
      </Stack>
    </Alert>
  );
};

type Asking = Readonly<{ what: "clear"; room: ShiftRoom }> | Readonly<{ what: "remove"; worktree: LeftWorktree }>;

/** What archives a shift of the project, joined in by the page: whether one can be archived, and asking about it. */
export interface Archiving {
  readonly can: (shiftId: string) => boolean;
  readonly ask: (shiftId: string) => void;
  /** What the shift's own card says of its archiving; nothing while there is nothing to say. */
  readonly lineOf: (shiftId: string) => ReactNode;
}

/** How what was asked of the worktrees of one shift stands. */
interface RoomDeeds {
  /** Whether build output is being cleared in one of them, or waits to be. */
  readonly clears: boolean;
  /** The worktrees that are being removed. */
  readonly removes: ReadonlySet<string>;
  /** What the last clear of each did. */
  readonly done: readonly BuildCleared[];
  /** Why the last clear or removal of each did not run. */
  readonly errors: readonly string[];
}
export type WithArchiving = (props: Readonly<{ projectId: string; children: (archiving: Archiving) => ReactNode }>) => ReactNode;

/** The setting that takes a shift's merged worktrees away. */
const REMOVES_WORKTREES = "shift.autoRemoveMergedWorktrees";

/** Whether the project's settings keep every worktree when its shift is archived. */
const useKeepsFolders = (projectId: string): boolean => useRuleSettings(projectId, PROJECT_SETTINGS).data?.settings.find(({ name }) => name === REMOVES_WORKTREES)?.value === false;

const NO_GIVES: readonly StorageGives[] = [];

/** What removing worktrees of the project, or their build output, gives back. */
export const useGives = (projectId: string): readonly StorageGives[] => useProjectStorage(projectId).data?.gives ?? NO_GIVES;

/** What a removal frees, in words. */
const useFreesText = (): ((freed: Freed) => string) => {
  const { t } = useTranslation(NAMESPACES.health);
  const format = useFormat();
  return (freed) => (freed.most === 0 ? t("storage.freesNothing") : t("storage.frees", { size: format.freed(freed) }));
};

/** The room each shift's worktrees take, as the page reads it now. */
export const useShiftRooms = (projectId: string): readonly ShiftRoom[] => {
  const trees = useProjectStorage(projectId).data?.trees;
  const left = useLeftWorktrees(projectId).data?.worktrees;
  const gives = useGives(projectId);
  const keepsFolders = useKeepsFolders(projectId);
  return useMemo(() => roomByShift(trees ?? [], left ?? [], gives, keepsFolders), [trees, left, gives, keepsFolders]);
};

/** The shifts whose worktrees take room, and what gives it back: clearing build output, archiving, or taking a worktree away. */
export const ShiftFolders = ({ projectId, archiving }: Readonly<{ projectId: string; archiving: Archiving }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const format = useFormat();
  const queryClient = useQueryClient();
  const rooms = useShiftRooms(projectId);
  const keepsFolders = useKeepsFolders(projectId);
  const left = useLeftWorktrees(projectId);
  const gives = useGives(projectId);
  const freesText = useFreesText();
  const leavesOf = ({ leaves }: ShiftRoom): string | null => {
    if (left.isPending) return t("tidy.reading");
    if (left.data === undefined) return null;
    return freesText(leaves.freed);
  };
  // One worktree at a time: clearing two at once would make each slower.
  const { click, of } = useClicksOn(`worktrees:${projectId}`, `worktrees:${projectId}`);
  const [asking, setAsking] = useState<Asking | null>(null);
  const deedsOf = ({ paths, clearing }: ShiftRoom): RoomDeeds => {
    const states = paths.map((path) => ({ path, ...of(path) }));
    return {
      clears: clearing || states.some(({ busy }) => busy === CLEAR_KEY),
      removes: new Set(states.flatMap(({ path, busy }) => (busy === REMOVE_WORKTREE_KEY ? [path] : []))),
      done: states.flatMap(({ done, result }) => (done === CLEAR_KEY ? [result as BuildCleared] : [])),
      errors: [...new Set(states.flatMap(({ error }) => (error === null ? [] : [error])))],
    };
  };
  const clearable = rooms.flatMap((room) => room.clearable.map((tree) => tree.path));
  const measureAgain = () => queryClient.invalidateQueries({ queryKey: QUERY_KEYS.projectStorage(projectId) });

  useAction(
    () => ({
      descriptor: {
        key: CLEAR_KEY,
        kind: ACTION_KINDS.destructive,
        description: "Clear the build output of one worktree of the project: only what a build or an install makes again. The worktree, its branch, its changes, and every report, result and piece of evidence stay. Nothing goes while its shift is at work or a program is in it.",
        projectArgument: "projectId",
        arguments: { type: "object", properties: { projectId: projectIdField(projectId), path: { type: "string", enum: enumOf(clearable), description: "The worktree's folder." } }, required: ["projectId", "path"], additionalProperties: false },
      },
      isAvailable: () => clearable.length > 0,
      run: async (args) => {
        const done = await clearBuild(projectId, requiredTextArgument(args, "path"));
        // The card says what the clear did beside the size that is left.
        await measureAgain();
        return done;
      },
    }),
    [projectId, clearable.join("|"), queryClient],
  );

  const confirmed = () => {
    if (asking === null) return;
    setAsking(null);
    if (asking.what === "clear") for (const { path } of asking.room.clearable) void click(path, CLEAR_KEY, { projectId, path });
    else void click(asking.worktree.path, REMOVE_WORKTREE_KEY, removalOf(projectId, asking.worktree)).then(() => measureAgain());
  };
  return (
    <div id="storage">
      <Section title={t("storage.shifts")}>
        <Stack gap="md">
          <Text size="sm" c="dimmed">{t("storage.shiftsAbout")}</Text>
          {rooms.length === 0 && <Text size="sm">{t("storage.noShifts")}</Text>}
          <div className={classes.cards}>
            <Folded items={rooms} rows={SHOWN_SHIFTS}>
              {(room) => (
                <ShiftCard
                  key={room.key}
                  room={room}
                  archivable={room.standing === STORAGE_STANDING.finished && room.shiftId !== null && archiving.can(room.shiftId)}
                  leaves={leavesOf(room)}
                  keepsFolders={keepsFolders}
                  deeds={deedsOf(room)}
                  archiving={room.shiftId === null ? null : archiving.lineOf(room.shiftId)}
                  onArchive={() => { if (room.shiftId !== null) archiving.ask(room.shiftId); }}
                  onClear={() => { setAsking({ what: "clear", room }); }}
                  freedBy={(worktree) => givenBack(gives, ({ path }) => path === worktree.path)}
                  onRemove={(worktree) => { setAsking({ what: "remove", worktree }); }}
                />
              )}
            </Folded>
          </div>
          <LeftWorktrees projectId={projectId} />
        </Stack>
      </Section>
      <ConfirmDialog
        opened={asking !== null}
        title={asking?.what === "clear" ? t("storage.confirm", { size: format.bytes(asking.room.build) }) : t("worktrees.confirm")}
        body={
          asking?.what === "remove" ? (
            <WhatWouldGo projectId={projectId} worktree={asking.worktree} />
          ) : (
            asking !== null && (
              <Stack gap="sm">
                <Text size="sm"><b>{t("storage.goes")}</b> {t("storage.clearGoes")}</Text>
                <Text size="sm"><b>{t("storage.staysHere")}</b> {t("storage.clearStays")}</Text>
                <Text size="sm"><b>{t("storage.back")}</b> {asking.room.cleared.most < asking.room.build ? t("storage.backShared", { size: format.freed(asking.room.cleared) }) : t("storage.backAll", { size: format.freed(asking.room.cleared) })}</Text>
                <Text size="sm"><b>{t("storage.after")}</b> {t("storage.clearAfter")}</Text>
                <Paths title={t("storage.where")} paths={asking.room.clearable.map((tree) => tree.path)} />
              </Stack>
            )
          )
        }
        action={asking?.what === "clear" ? t("storage.clear") : t("storage.remove")}
        onClose={() => { setAsking(null); }}
        onConfirm={confirmed}
      />
    </div>
  );
};
