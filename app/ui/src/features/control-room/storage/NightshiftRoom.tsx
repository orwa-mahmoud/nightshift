import type { NightshiftRoomResponse } from "@contracts/agent-sessions";
import { STORAGE_STATES, type StorageParts } from "@contracts/health";
import { NAMESPACES } from "@core/constants";
import { isoOf } from "@core/time";
import { Anchor, Button, ColorSwatch, Group, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { projectTabPath } from "@shared/project-tabs";
import { PART_COLOURS, PARTS, StorageBar } from "@shared/projects/StorageBar";
import { Folded } from "@shared/ui/Folded";
import { ListRow } from "@shared/ui/listed";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { IconRefresh } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { useMeasureNightshift, useNightshiftRoom } from "./api";

type Room = NightshiftRoomResponse["projects"][number];

const ICON = 14;
const NO_PARTS: StorageParts = { build: 0, worktrees: 0, logs: 0, records: 0 };

const partsOf = (rooms: readonly Room[]): StorageParts =>
  rooms.reduce((sum, { storage: { parts } }) => (parts === null ? sum : { build: sum.build + parts.build, worktrees: sum.worktrees + parts.worktrees, logs: sum.logs + parts.logs, records: sum.records + parts.records }), NO_PARTS);

/** One project: what its Nightshift folder takes, and the way to the page that cleans it up. */
const ProjectRoom = ({ room: { projectId, name, storage } }: Readonly<{ room: Room }>) => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const format = useFormat();
  const isMeasured = storage.state === STORAGE_STATES.measured && storage.bytes !== null;
  const unmeasured = storage.state === STORAGE_STATES.unmeasured ? t("storage.nightshift.measuring") : t("storage.nightshift.unread");
  return (
    <ListRow testId="nightshift-room">
      <Group justify="space-between" wrap="nowrap" gap="sm">
        <Text size="sm" truncate><bdi>{name}</bdi></Text>
        <Group gap="sm" wrap="nowrap" style={{ flex: "none" }}>
          <Text size="sm" {...(isMeasured ? { fw: 600 } : { c: "dimmed" })}>{isMeasured ? format.bytes(storage.bytes) : unmeasured}</Text>
          <Anchor component={Link} to={projectTabPath(projectId, "health")} size="sm" aria-label={t("storage.nightshift.cleanOf", { project: name })}>{t("storage.nightshift.clean")}</Anchor>
        </Group>
      </Group>
    </ListRow>
  );
};

/** The room Nightshift's own records, worktrees and build output take, in all projects and in each. */
export const NightshiftRoom = () => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const { t: tHealth } = useTranslation(NAMESPACES.health);
  const format = useFormat();
  const read = useNightshiftRoom();
  const again = useMeasureNightshift();
  const rooms = [...(read.data?.projects ?? [])].sort((left, right) => (right.storage.bytes ?? 0) - (left.storage.bytes ?? 0));
  const parts = partsOf(rooms);
  const measured = rooms.flatMap(({ storage }) => storage.at ?? []);
  return (
    <Section title={t("storage.nightshift.title")}>
      <QueryState isPending={read.isPending} error={read.error} hasData={read.data !== undefined} onRetry={() => void read.refetch()}>
        <Stack gap="sm" data-testid="nightshift-rooms">
          <Group justify="space-between" align="baseline">
            <Text size="xl" fw={600}>{format.bytes(rooms.reduce((sum, { storage }) => sum + (storage.bytes ?? 0), 0))}</Text>
            <Button variant="subtle" size="compact-sm" leftSection={<IconRefresh size={ICON} />} loading={again.isPending} onClick={() => { again.mutate(); }}>{t("storage.nightshift.again")}</Button>
          </Group>
          {again.isError && <StateView state={{ kind: "failed", message: t("storage.nightshift.notMeasured") }} />}
          <StorageBar parts={parts} />
          <Stack gap={4}>
            {PARTS.map((part) => (
              <Group key={part} gap={6} wrap="nowrap">
                <ColorSwatch size={10} color={`var(--mantine-color-${PART_COLOURS[part]}-filled)`} withShadow={false} />
                <Text size="sm" style={{ flex: 1 }}>{tHealth(`storage.parts.${part}`)}</Text>
                <Text size="sm">{format.bytes(parts[part])}</Text>
              </Group>
            ))}
          </Stack>
          {rooms.length === 0 ? <Text size="sm" c="dimmed">{t("storage.nightshift.none")}</Text> : <div><Folded items={rooms}>{(room) => <ProjectRoom key={room.projectId} room={room} />}</Folded></div>}
          {measured.length > 0 && <Text size="xs" c="dimmed">{t("storage.nightshift.measured", { when: format.dateTime(isoOf(Math.min(...measured))) })}</Text>}
        </Stack>
      </QueryState>
    </Section>
  );
};
