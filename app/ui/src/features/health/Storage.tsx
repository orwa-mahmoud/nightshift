import { ACTION_KINDS } from "@contracts/catalog";
import { STORAGE_COLOURS, STORAGE_STANDING, STORAGE_STATES, type ProjectStorage, type StorageTree } from "@contracts/health";
import type { ShiftSummary } from "@contracts/shifts";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Alert, Anchor, Badge, Button, Group, Stack, Text } from "@mantine/core";
import { enumOf, projectIdField, requiredTextArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useClick } from "@shared/catalog/use-click";
import { useFormat } from "@shared/format";
import { projectTabPath } from "@shared/project-tabs";
import { ConfirmDialog } from "@shared/ui/ConfirmButton";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { IconArchive, IconTrash } from "@tabler/icons-react";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { fileShift, useShifts } from "@features/shifts/api";
import { requestArgument, requestFields } from "@features/shifts/archive-choices";
import { ArchiveDialog } from "@features/shifts/ArchiveDialog";
import { refreshAfterArchiving } from "@features/shifts/ArchiveShift";
import { isArchivable } from "@shared/shifts/standing";
import { useProjectStorage } from "./api";
import { PathText, Row } from "./parts";

const ARCHIVE_KEY = "health.archive-shift";
const REMOVE_KEY = "health.remove-worktree";

const COLOUR_OF = {
  [STORAGE_COLOURS.none]: "gray",
  [STORAGE_COLOURS.warn]: "yellow",
  [STORAGE_COLOURS.alert]: "red",
} as const;

const whenOf = (at: number | null): string | null => (at === null ? null : new Date(at).toISOString());

/** The colour in words, never colour alone. */
const ColourWords = ({ storage }: Readonly<{ storage: ProjectStorage }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  if (storage.colour === STORAGE_COLOURS.none) return <Text size="sm">{t("storage.under")}</Text>;
  return (
    <Badge color={COLOUR_OF[storage.colour]} variant="light">
      {t(`storage.colour.${storage.colour}`)}
    </Badge>
  );
};

/** One worktree that holds room: its tip, and Archive it, Remove, or why it has no button. */
const TreeTip = ({
  tree,
  shift,
  onArchive,
  onRemove,
}: Readonly<{
  tree: StorageTree;
  shift: ShiftSummary | undefined;
  onArchive: () => void;
  onRemove: () => void;
}>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const format = useFormat();
  return (
    <Row testId="storage-tree">
      <Group justify="space-between" wrap="nowrap" align="flex-start">
        <Stack gap={2} style={{ minWidth: 0 }}>
          <PathText path={tree.path} />
          <Text size="sm">
            {t("storage.tree", { shift: tree.shift, size: format.bytes(tree.bytes), build: format.bytes(tree.build) })}
          </Text>
          {tree.standing === STORAGE_STANDING.open && <Text size="sm" c="dimmed">{t("storage.open")}</Text>}
          {tree.standing === STORAGE_STANDING.archivable && <Text size="sm" c="dimmed">{t("storage.archiveTip")}</Text>}
          {tree.standing === STORAGE_STANDING.archived && tree.canRemove && <Text size="sm" c="dimmed">{t("storage.removeTip")}</Text>}
          {tree.standing === STORAGE_STANDING.archived && !tree.canRemove && tree.stays !== null && (
            <Text size="sm" c="dimmed">{t(`worktrees.stays.${tree.stays}`)}</Text>
          )}
        </Stack>
        {tree.standing === STORAGE_STANDING.archivable && shift !== undefined && isArchivable(shift) && (
          <Button size="compact-sm" variant="light" leftSection={<IconArchive size={14} />} onClick={onArchive}>
            {t("storage.archive")}
          </Button>
        )}
        {tree.canRemove && (
          <Button size="compact-sm" variant="light" color="red" leftSection={<IconTrash size={14} />} onClick={onRemove}>
            {t("worktrees.remove")}
          </Button>
        )}
      </Group>
    </Row>
  );
};

/** How much room the project's Nightshift folder takes, its parts, and what clears a large one. */
export const Storage = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const format = useFormat();
  const queryClient = useQueryClient();
  const read = useProjectStorage(projectId);
  const shifts = useShifts(projectId);
  const { click, error } = useClick();
  const [archiving, setArchiving] = useState<ShiftSummary | null>(null);
  const [removing, setRemoving] = useState<string | null>(null);
  const storage = read.data;
  const listed = shifts.data?.shifts ?? [];
  const trees = (storage?.trees ?? []).filter((tree) => tree.bytes > 0);
  const archivable = listed.filter(isArchivable);

  useAction(
    () => ({
      descriptor: {
        key: ARCHIVE_KEY,
        kind: ACTION_KINDS.destructive,
        description: "Archive a finished or paused shift of the project from its Health page: each unfinished item becomes a draft or is closed as already done or not needed, each open decision is kept open in the project or answered first, open findings go to the project, and its folder moves to the Archive. A paused shift cannot be resumed afterwards. Nothing moves while an item or decision has no choice: ask the person about each.",
        projectArgument: "projectId",
        arguments: {
          type: "object",
          properties: { projectId: projectIdField(projectId), shiftId: { type: "string", enum: enumOf(archivable.map((shift) => shift.id)), description: "The shift to archive." }, ...requestFields(archivable) },
          required: ["projectId", "shiftId"],
          additionalProperties: false,
        },
      },
      isAvailable: () => archivable.length > 0,
      run: async (args) => {
        const shiftId = requiredTextArgument(args, "shiftId");
        const receipt = await fileShift(projectId, shiftId, requestArgument(args));
        refreshAfterArchiving(queryClient, projectId);
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.projectStorage(projectId) });
        return receipt;
      },
    }),
    [projectId, archivable.map((shift) => shift.id).join("|"), queryClient],
  );

  const measured = storage?.state === STORAGE_STATES.measured && storage.bytes !== null;
  return (
    <div id="storage">
      <Section title={t("storage.title")}>
        <Stack gap="sm" data-testid="storage">
          <Text size="sm" c="dimmed">{t("storage.about")}</Text>
          {error !== null && <StateView state={{ kind: "failed", message: error }} />}
          <QueryState isPending={read.isPending} error={read.error} hasData={storage !== undefined} onRetry={() => void read.refetch()}>
            {storage !== undefined && storage.state === STORAGE_STATES.failed && (
              <Alert color="orange" variant="light" role="status">{t("storage.unread")}</Alert>
            )}
            {storage !== undefined && storage.state === STORAGE_STATES.unmeasured && (
              <Text size="sm" role="status">{t("storage.measuring")}</Text>
            )}
            {storage !== undefined && measured && storage.bytes !== null && (
              <Stack gap="sm">
                <Group gap="sm">
                  <Text fw={600}>{format.bytes(storage.bytes)}</Text>
                  <ColourWords storage={storage} />
                  {storage.at !== null && <Text size="sm" c="dimmed">{t("storage.measured", { when: format.dateTime(whenOf(storage.at)) })}</Text>}
                </Group>
                {storage.parts === null ? (
                  <Text size="sm" role="status">{t("storage.measuring")}</Text>
                ) : (
                  <Stack gap={4}>
                    <Text size="sm">{t("storage.parts.worktrees", { size: format.bytes(storage.parts.worktrees) })}</Text>
                    <Text size="sm">{t("storage.parts.build", { size: format.bytes(storage.parts.build) })}</Text>
                    <Text size="sm">{t("storage.parts.logs", { size: format.bytes(storage.parts.logs) })}</Text>
                    <Text size="sm">{t("storage.parts.records", { size: format.bytes(storage.parts.records) })}</Text>
                  </Stack>
                )}
                {storage.parts !== null && storage.parts.build > 0 && (
                  <Text size="sm" c="dimmed">{t("storage.buildTip")}</Text>
                )}
                {storage.parts !== null && storage.parts.logs > 0 && (
                  <Text size="sm">
                    {t("storage.logsTip")}{" "}
                    <Anchor component={Link} to={projectTabPath(projectId, "archive")}>{t("storage.logsLink")}</Anchor>
                  </Text>
                )}
                {trees.map((tree) => (
                  <TreeTip
                    key={tree.path}
                    tree={tree}
                    shift={listed.find((shift) => shift.id === tree.shiftId)}
                    onArchive={() => {
                      const found = listed.find((shift) => shift.id === tree.shiftId);
                      if (found !== undefined) setArchiving(found);
                    }}
                    onRemove={() => { setRemoving(tree.path); }}
                  />
                ))}
              </Stack>
            )}
          </QueryState>
        </Stack>
      </Section>
      {archiving !== null && (
        <ArchiveDialog
          projectId={projectId}
          opened
          shifts={[archiving]}
          onClose={() => { setArchiving(null); }}
          onConfirm={(requests) => {
            click(ARCHIVE_KEY, { projectId, shiftId: archiving.id, ...requests[archiving.id] });
            setArchiving(null);
          }}
        />
      )}
      <ConfirmDialog
        opened={removing !== null}
        title={t("worktrees.confirm")}
        body={<Text size="sm">{t("worktrees.confirmBody")}</Text>}
        action={t("worktrees.remove")}
        onClose={() => { setRemoving(null); }}
        onConfirm={() => {
          const path = removing ?? "";
          setRemoving(null);
          void click(REMOVE_KEY, { projectId, path }).then((ran) => {
            if (ran) void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.projectStorage(projectId) });
          });
        }}
      />
    </div>
  );
};
