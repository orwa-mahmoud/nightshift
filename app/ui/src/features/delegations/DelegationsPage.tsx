import type { Delegation, DelegationChange } from "@contracts/delegation";
import type { Receipt } from "@contracts/catalog";
import { RECEIPT_STATUSES } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { Badge, Button, Group, Modal, Paper, Stack, Text } from "@mantine/core";
import { reportError } from "@shared/api/report-error";
import { clickCall, useCatalog } from "@shared/catalog/context";
import { useReceiptProblem } from "@shared/catalog/receipt-problem";
import { useSessions } from "@shared/chat/api";
import { changeDelegation, grantDelegation, refreshDelegations, revokeDelegation, useDelegations } from "@shared/delegation/api";
import { useRepresentativeName } from "@shared/delegation/OnBehalf";
import { useFormat } from "@shared/format";
import { useProjects } from "@shared/projects/use-projects";
import { PageHeading } from "@shared/ui/PageActions";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import surfaces from "@shared/ui/surfaces.module.css";
import { StateView } from "@shared/ui/StateView";
import { IconPencil, IconPlus } from "@tabler/icons-react";
import { useQueryClient } from "@tanstack/react-query";
import { useCallback, useState } from "react";
import { useTranslation } from "react-i18next";
import { CallHistory } from "./CallHistory";
import { DelegationForm } from "./DelegationForm";
import { changeOf, DELEGATION_STANDINGS, type DelegationDraft, draftOf, EMPTY_DRAFT, grantOf, standingOf } from "./draft";
import { useDelegationActions } from "./use-delegation-actions";

/** Every change the page makes, each followed by reading the delegations again. */
export const useDelegationChanges = () => {
  const queryClient = useQueryClient();
  const after = async (change: Promise<unknown>): Promise<unknown> => {
    const result = await change;
    refreshDelegations(queryClient);
    return result;
  };
  return {
    grant: (change: DelegationChange) => after(grantDelegation(change)),
    change: (id: string, change: DelegationChange) => after(changeDelegation(id, change)),
    revoke: (id: string) => after(revokeDelegation(id)),
  };
};

export type DelegationChanges = ReturnType<typeof useDelegationChanges>;

/** Runs one of the person's clicks through the catalog, as their own call, and keeps what went wrong. */
const usePersonCall = () => {
  const { t: tCommon } = useTranslation();
  const catalog = useCatalog();
  const problemOf = useReceiptProblem();
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const run = useCallback(
    async (key: string, args: Readonly<Record<string, unknown>>): Promise<boolean> => {
      setPending(true);
      setError(null);
      try {
        const receipt: Receipt = await catalog.execute(clickCall(key, args));
        if (receipt.status === RECEIPT_STATUSES.executed) return true;
        setError(problemOf(receipt));
        return false;
      } catch (cause) {
        reportError(cause, key);
        setError(tCommon("errors.internal"));
        return false;
      } finally {
        setPending(false);
      }
    },
    [catalog, problemOf, tCommon],
  );
  return { run, pending, error };
};

/** The names a list of ids reads as, or the words for all of them when it is empty. */
const namesOf = (ids: readonly string[], lookup: (id: string) => string | undefined, every: string): string =>
  ids.length === 0 ? every : ids.map((id) => lookup(id) ?? id).join(", ");

const DelegationCard = ({ delegation, onEdit }: Readonly<{ delegation: Delegation; onEdit: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.delegation);
  const format = useFormat();
  const nameOf = useRepresentativeName();
  const projects = useProjects().data?.projects ?? [];
  const sessions = useSessions().data?.sessions ?? [];
  const revoke = usePersonCall();
  const standing = standingOf(delegation, new Date());
  const name = nameOf(delegation.representative);
  const projectName = (id: string) => projects.find((project) => project.id === id)?.name;
  const sessionName = (id: string) => sessions.find((session) => session.id === id)?.title;
  return (
    <Paper p="sm" radius="md" className={surfaces.solid} data-testid="delegation" data-delegation={delegation.id} data-standing={standing} style={{ opacity: standing === DELEGATION_STANDINGS.active ? 1 : 0.7 }}>
      <Stack gap={6}>
        <Group gap="xs" wrap="nowrap">
          <Text fw={600} size="sm">
            {name}
          </Text>
          <Badge variant="light">{t(`levels.${delegation.level}.name`)}</Badge>
          {standing !== DELEGATION_STANDINGS.active && (
            <Badge variant="light" color="gray">
              {standing === DELEGATION_STANDINGS.revoked ? t("list.revokedAt", { at: format.dateTime(delegation.revokedAt) }) : t("list.ended")}
            </Badge>
          )}
        </Group>
        <Text size="xs">{t("list.projects", { list: namesOf(delegation.projects, projectName, t("form.everyProject")) })}</Text>
        <Text size="xs">{t("list.actions", { list: namesOf(delegation.actions, () => undefined, t("form.everyAction")) })}</Text>
        <Text size="xs">{t("list.sessions", { list: namesOf(delegation.sessions, sessionName, t("form.everySession")) })}</Text>
        <Text size="xs">{delegation.decisions ? t("list.decisionsYes") : t("list.decisionsNo")}</Text>
        <Text size="xs" c="dimmed">
          {delegation.until === null ? t("list.untilRevoked") : t("list.until", { at: format.dateTime(delegation.until) })}
        </Text>
        {standing === DELEGATION_STANDINGS.active && (
          <Group gap="xs">
            <Button size="compact-xs" variant="light" leftSection={<IconPencil size={14} />} aria-label={t("actions.changeOf", { name })} onClick={onEdit}>
              {t("actions.change")}
            </Button>
            <Button size="compact-xs" variant="subtle" color="red" aria-label={t("actions.revokeOf", { name })} loading={revoke.pending} onClick={() => { void revoke.run("delegation.revoke", { id: delegation.id }); }}>
              {t("actions.revoke")}
            </Button>
          </Group>
        )}
        {revoke.error !== null && <StateView state={{ kind: "failed", message: revoke.error }} />}
      </Stack>
    </Paper>
  );
};

type Editing = { readonly kind: "grant" } | { readonly kind: "change"; readonly delegation: Delegation };

/**
 * What the person lets a representative do for them: grant, change and revoke delegations, each
 * by their own click, and see what agents did, with who stood behind each call. Nothing here is
 * needed to work by hand: with no delegation, every agent's write waits for the person.
 */
export const DelegationsPage = () => {
  const { t } = useTranslation(NAMESPACES.delegation);
  const delegations = useDelegations();
  const changes = useDelegationChanges();
  const save = usePersonCall();
  const [editing, setEditing] = useState<Editing | null>(null);
  const list = delegations.data?.delegations;
  useDelegationActions(list, changes);
  const now = new Date();
  const active = (list ?? []).filter((delegation) => standingOf(delegation, now) === DELEGATION_STANDINGS.active);
  const kept = (list ?? []).filter((delegation) => standingOf(delegation, now) !== DELEGATION_STANDINGS.active);
  const submit = (draft: DelegationDraft) => {
    if (editing === null) return;
    const call = editing.kind === "grant" ? save.run("delegation.grant", { ...grantOf(draft) }) : save.run("delegation.change", { id: editing.delegation.id, ...changeOf(editing.delegation, draft) });
    void call.then((done) => { if (done) setEditing(null); });
  };
  const card = (delegation: Delegation) => <DelegationCard key={delegation.id} delegation={delegation} onEdit={() => { setEditing({ kind: "change", delegation }); }} />;
  return (
    <Stack gap="lg">
      <PageHeading name={t("title")} />
      <Text size="sm">{t("intro")}</Text>
      <QueryState isPending={delegations.isPending} error={delegations.error} hasData={list !== undefined} onRetry={() => void delegations.refetch()}>
        {list !== undefined && (
          <Section title={t("list.label")}>
            <Stack gap="sm">
              <Group gap="xs">
                <Button size="xs" leftSection={<IconPlus size={14} />} onClick={() => { setEditing({ kind: "grant" }); }}>
                  {t("actions.grantNew")}
                </Button>
              </Group>
              {active.length === 0 ? <Text size="sm" c="dimmed">{t("list.empty")}</Text> : active.map(card)}
              {kept.length > 0 && (
                <>
                  <Text size="sm" fw={500}>
                    {t("list.kept")}
                  </Text>
                  {kept.map(card)}
                </>
              )}
            </Stack>
          </Section>
        )}
      </QueryState>
      <Section title={t("history.label")}>
        <CallHistory />
      </Section>
      <Modal opened={editing !== null} onClose={() => { setEditing(null); }} title={editing?.kind === "change" ? t("actions.change") : t("actions.grantNew")} size="lg">
        {editing !== null && (
          <Stack gap="sm">
            <DelegationForm
              initial={editing.kind === "change" ? draftOf(editing.delegation) : EMPTY_DRAFT}
              granting={editing.kind === "grant"}
              busy={save.pending}
              onSave={submit}
              onCancel={() => { setEditing(null); }}
            />
            {save.error !== null && <StateView state={{ kind: "failed", message: save.error }} />}
          </Stack>
        )}
      </Modal>
    </Stack>
  );
};
