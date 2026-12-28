import { ACTION_KINDS } from "@contracts/catalog";
import { type MigrateRequest, type MigrateResponse, PROJECT_PATHS, type ProjectSummary } from "@contracts/projects";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { leftToRight } from "@core/direction";
import { Alert, Button, Code, List, Stack, Text } from "@mantine/core";
import { sendJson } from "@shared/api/client";
import { useAction } from "@shared/catalog/context";
import { useClick } from "@shared/catalog/use-click";
import { useProjectNames } from "@shared/project-names";
import { Dialog } from "@shared/ui/Dialog";
import { DialogFooter } from "@shared/ui/DialogFooter";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { recordsRefused } from "./records";

const migrateProject = (request: MigrateRequest) => sendJson<MigrateResponse>(PROJECT_PATHS.migrate, "POST", request);

/** What migrating changes, counted, with the command's own list to open; or what stands in its way. */
const Preview = ({ preview }: Readonly<{ preview: MigrateResponse }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const [listed, setListed] = useState(false);
  const counts = (["moves", "lists", "settings", "links", "decisions"] as const).filter((kind) => preview[kind] > 0);
  return (
    <Stack gap="sm">
      {preview.atWork.length > 0 && (
        <Alert color="orange" variant="light" data-testid="migrate-at-work">
          {preview.atWork.map((name) => <Text key={name} size="sm">{name === "" ? t("migrate.atWorkUnnamed") : t("migrate.atWork", { name: leftToRight(name) })}</Text>)}
        </Alert>
      )}
      {preview.able && (
        <>
          <Text size="sm">{t("migrate.changes")}</Text>
          <List size="sm">{counts.map((kind) => <List.Item key={kind}>{t(`migrate.${kind}`, { number: preview[kind] })}</List.Item>)}</List>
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
  const preview = useQuery({ queryKey: [...QUERY_KEYS.projects, "migrate", project.id], queryFn: () => migrateProject({ projectId: project.id, apply: false }), enabled: asking, gcTime: 0, staleTime: 0 });
  useAction(
    () => ({
      descriptor: {
        key,
        kind: ACTION_KINDS.destructive,
        description,
        on: { projectId: project.id },
        arguments: { type: "object", properties: {}, required: [], additionalProperties: false },
      },
      run: async () => {
        const answer = await migrateProject({ projectId: project.id, apply: true });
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
            {preview.data !== undefined && <Preview preview={preview.data} />}
          </QueryState>
          <DialogFooter note={error !== null && <StateView state={{ kind: "failed", message: error }} />}>
            {preview.data?.able === false && <Button variant="default" loading={preview.isFetching} onClick={() => void preview.refetch()}>{t("migrate.again")}</Button>}
            <Button variant="default" onClick={() => { setAsking(false); }}>{t("migrate.notNow")}</Button>
            <Button loading={busy !== null} disabled={preview.data?.able !== true} onClick={() => { void click(key, {}).then((ran) => { if (!ran) void preview.refetch(); }); }}>{t("migrate.label")}</Button>
          </DialogFooter>
        </Stack>
      </Dialog>
    </>
  );
};
