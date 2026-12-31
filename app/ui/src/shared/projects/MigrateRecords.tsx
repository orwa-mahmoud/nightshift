import { ACTION_KINDS } from "@contracts/catalog";
import type { CatalogCopy } from "@contracts/catalogs";
import { type MigrateRequest, type MigrateResponse, PROJECT_PATHS, type ProjectSummary, type ShiftAtWork, type StopToMigrateRequest } from "@contracts/projects";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { leftToRight } from "@core/direction";
import { SECOND_MS } from "@core/time";
import { Alert, Button, Checkbox, Code, Group, List, Stack, Text } from "@mantine/core";
import { sendJson } from "@shared/api/client";
import { textArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { CopyName, isUnneeded } from "@shared/catalogs/copies";
import { useClick } from "@shared/catalog/use-click";
import { useProjectNames } from "@shared/project-names";
import { ConfirmButton } from "@shared/ui/ConfirmButton";
import { Dialog } from "@shared/ui/Dialog";
import { DialogFooter } from "@shared/ui/DialogFooter";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { recordsRefused } from "./records";

const migrateProject = (request: MigrateRequest) => sendJson<MigrateResponse>(PROJECT_PATHS.migrate, "POST", request);

/** How often the window looks again while something stands in the way of migrating. */
const BLOCKED_EVERY_MS = 3 * SECOND_MS;

const stopToMigrate = (request: StopToMigrateRequest) => sendJson<MigrateResponse>(PROJECT_PATHS.stopToMigrate, "POST", request);

/** One shift that stands in the way, with the button that stops it; or that it is stopping. */
const AtWork = ({ one: { shift, stopping }, stopKey }: Readonly<{ one: ShiftAtWork; /** The action that stops it. */ stopKey: string }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const { call, busy, error } = useClick();
  const name = leftToRight(shift);
  const isNamed = shift !== "";
  const standing = stopping ? "stopping" : "atWork";
  return (
    <Stack gap="xs">
      <Group justify="space-between" wrap="wrap">
        <Text size="sm" flex="1 1 16rem">{isNamed ? t(`migrate.${standing}`, { name }) : t(`migrate.${standing}Unnamed`)}</Text>
        {!stopping && <ConfirmButton size="compact-sm" variant="light" loading={busy !== null} label={t("migrate.stop")} title={isNamed ? t("migrate.stopTitle", { name }) : t("migrate.stopTitleUnnamed")} body={t("migrate.stopBody")} onConfirm={() => { call(stopKey, { shift }); }} />}
      </Group>
      {error !== null && <StateView state={{ kind: "failed", message: error }} />}
    </Stack>
  );
};

interface PickProps {
  /** The team's copies, by id, that go too. */
  readonly picked: readonly string[];
  readonly onPick: (picked: string[]) => void;
}

/** What the project keeps of the catalogs that does not go by itself: the team's copies, each to pick, and what differs from the shared ones. */
const CatalogsKept = ({ copies, picked, onPick }: Readonly<{ copies: readonly CatalogCopy[] } & PickProps>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const teams = copies.filter((copy) => isUnneeded(copy) && copy.forTeam);
  const own = copies.filter((copy) => !isUnneeded(copy));
  return (
    <>
      {teams.length > 0 && (
        <Checkbox.Group label={t("migrate.copiesTeam")} value={[...picked]} onChange={onPick}>
          <Stack gap="xs" mt="xs">
            {teams.map((copy) => <Checkbox key={copy.id} size="sm" value={copy.id} label={<CopyName copy={copy} />} />)}
          </Stack>
        </Checkbox.Group>
      )}
      {own.length > 0 && (
        <Stack gap={4}>
          <Text size="sm">{t("migrate.copiesStay")}</Text>
          <List size="sm">{own.map((copy) => <List.Item key={copy.id}><CopyName copy={copy} /></List.Item>)}</List>
        </Stack>
      )}
    </>
  );
};

/** What migrating changes, counted, with the command's own list to open; or what stands in its way. */
const Preview = ({ preview, stopKey, picked, onPick }: Readonly<{ preview: MigrateResponse; /** The action that stops a shift in the way. */ stopKey: string } & PickProps>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const [listed, setListed] = useState(false);
  const going = preview.copies.filter((copy) => isUnneeded(copy) && (!copy.forTeam || picked.includes(copy.id))).length;
  const counts = [...(["moves", "lists", "contracts", "settings", "links", "decisions", "snags"] as const).map((kind) => ({ kind, number: preview[kind] })), { kind: "copies" as const, number: going }].filter(({ number }) => number > 0);
  return (
    <Stack gap="sm">
      {preview.atWork.length > 0 && (
        <Alert color="orange" variant="light" data-testid="migrate-at-work">
          <Stack gap="sm">{preview.atWork.map((one) => <AtWork key={one.shift} one={one} stopKey={stopKey} />)}</Stack>
        </Alert>
      )}
      {preview.able && (
        <>
          <Text size="sm">{t("migrate.changes")}</Text>
          <List size="sm">{counts.map(({ kind, number }) => <List.Item key={kind}>{t(`migrate.${kind}`, { number })}</List.Item>)}</List>
          <CatalogsKept copies={preview.copies} picked={picked} onPick={onPick} />
          <Text size="sm" c="dimmed">{t("migrate.shared")}</Text>
        </>
      )}
      {!preview.able && preview.atWork.length === 0 && <Text size="sm">{t("migrate.blocked")}</Text>}
      <Button variant="subtle" size="compact-xs" style={{ alignSelf: "flex-start" }} aria-expanded={listed} onClick={() => { setListed(!listed); }}>
        {t(listed ? "migrate.hide" : "migrate.show")}
      </Button>
      {listed && <Code block dir="ltr" mah={320} style={{ overflow: "auto" }}>{preview.said}</Code>}
    </Stack>
  );
};

interface Props {
  readonly project: Pick<ProjectSummary, "id" | "name">;
  /** What migrating does for this project, for an agent that is asked for it. */
  readonly description: string;
  /** What follows once the records are migrated. */
  readonly onDone: () => Promise<unknown>;
}

/** The button that migrates a project's records: it says what changes, and changes it once the person agrees. */
export const MigrateRecords = ({ project, description, onDone }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const key = `project.migrate.${project.id}`;
  const name = useProjectNames().get(project.id) ?? project.name;
  const { click, busy, error } = useClick();
  const [asking, setAsking] = useState(false);
  const [checking, setChecking] = useState(false);
  const [picked, setPicked] = useState<readonly string[]>([]);
  const queryClient = useQueryClient();
  const stopKey = `${key}.stopShift`;
  const queryKey = [...QUERY_KEYS.projects, "migrate", project.id];
  const preview = useQuery({
    queryKey,
    queryFn: () => migrateProject({ projectId: project.id, apply: false }),
    enabled: asking,
    gcTime: 0,
    staleTime: 0,
    // A shift stopped elsewhere, or one that has left, makes way without a click.
    refetchInterval: ({ state }) => (state.data?.able === false ? BLOCKED_EVERY_MS : false),
  });
  const again = () => {
    setChecking(true);
    void preview.refetch().finally(() => { setChecking(false); });
  };
  useAction(
    () => ({
      descriptor: {
        key: stopKey,
        kind: ACTION_KINDS.destructive,
        description: `Stop a shift at work in the project ${project.name}, so that the project can be migrated. Its unfinished items stay open, and it can be resumed after the migration.`,
        on: { projectId: project.id },
        arguments: { type: "object", properties: { shift: { type: "string", description: "The shift's name, as the window gives it." } }, required: ["shift"], additionalProperties: false },
      },
      isAvailable: () => asking,
      run: async (args) => {
        const answer = await stopToMigrate({ projectId: project.id, shift: textArgument(args.shift) });
        queryClient.setQueryData(queryKey, answer);
        return { atWork: answer.atWork };
      },
    }),
    [stopKey, project.id, project.name, asking],
  );
  useAction(
    () => ({
      descriptor: {
        key,
        kind: ACTION_KINDS.destructive,
        description,
        on: { projectId: project.id },
        arguments: { type: "object", properties: { teamCopies: { type: "string", description: "Catalog copies the project's team gets through Git that go too, by the ids the window lists, between commas. Leave it out to keep them all." } }, required: [], additionalProperties: false },
      },
      run: async (args) => {
        const teamCopies = textArgument(args.teamCopies).split(",").map((id) => id.trim()).filter((id) => id !== "");
        const answer = await migrateProject({ projectId: project.id, teamCopies, apply: true });
        if (!answer.done) throw recordsRefused(PROJECT_PATHS.migrate, answer.said);
        await onDone();
        return { migrated: project.name };
      },
    }),
    [key, project.id, project.name, description, onDone],
  );
  return (
    <>
      <Button size="compact-sm" onClick={() => { setAsking(true); }}>{t("migrate.label")}</Button>
      <Dialog opened={asking} onClose={() => { setAsking(false); }} title={t("migrate.title", { name })} size="lg">
        <Stack gap="md">
          <QueryState isPending={preview.isPending} error={preview.error} hasData={preview.data !== undefined} onRetry={() => void preview.refetch()}>
            {preview.data !== undefined && <Preview preview={preview.data} stopKey={stopKey} picked={picked} onPick={setPicked} />}
          </QueryState>
          <DialogFooter note={error !== null && <StateView state={{ kind: "failed", message: error }} />}>
            {preview.data?.able === false && <Button variant="default" loading={checking} onClick={again}>{t("migrate.again")}</Button>}
            <Button variant="default" onClick={() => { setAsking(false); }}>{t("migrate.notNow")}</Button>
            <Button loading={busy !== null} disabled={preview.data?.able !== true} onClick={() => { void click(key, picked.length === 0 ? {} : { teamCopies: picked.join(",") }).then((ran) => { if (!ran) void preview.refetch(); }); }}>{t("migrate.label")}</Button>
          </DialogFooter>
        </Stack>
      </Dialog>
    </>
  );
};
