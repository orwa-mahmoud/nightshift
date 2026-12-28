import { type ListColumns, useListColumns } from "@shared/table/list-columns";
import type { ColumnInput } from "@adapttable/mantine";
import { CatalogTable } from "@shared/table/CatalogTable";
import { ConfirmButton } from "@shared/ui/ConfirmButton";
import type { TFunction } from "i18next";
import type { Delegation, DelegationChange } from "@contracts/delegation";
import type { Receipt } from "@contracts/catalog";
import { RECEIPT_STATUSES } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { MINUTE_MS } from "@core/time";
import { Badge, Button, Group, Stack, Text } from "@mantine/core";
import { Dialog } from "@shared/ui/Dialog";
import { reportError } from "@shared/api/report-error";
import { clickCall, useCatalog } from "@shared/catalog/context";
import { useReceiptProblem } from "@shared/catalog/receipt-problem";
import { changeDelegation, grantDelegation, refreshDelegations, revokeDelegation, useDelegations } from "@shared/delegation/api";
import { answersDecisions, useChangeWords } from "@shared/delegation/change-words";
import { useRepresentativeName } from "@shared/delegation/OnBehalf";
import { useDelegationNames } from "@shared/delegation/use-names";
import { useFormat } from "@shared/format";
import { useNow } from "@shared/hooks/use-now";
import { useSettingsTrail } from "@shared/more-pages";
import { PageHeading, PagePrimary } from "@shared/ui/PageActions";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { useUnsaved } from "@shared/ui/use-unsaved";
import { IconPencil, IconShieldCheck } from "@tabler/icons-react";
import { useQueryClient } from "@tanstack/react-query";
import { useCallback, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { CallHistory } from "./CallHistory";
import { DelegationForm } from "./DelegationForm";
import { actsAlone, changeOf, DELEGATION_STANDINGS, type DelegationDraft, draftOf, EMPTY_DRAFT, grantOf, makesChanges, standingOf } from "./draft";
import { useDelegationActions } from "./use-delegation-actions";

/** Every change the page makes, each followed by reading the delegations again. */
const useDelegationChanges = () => {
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
  const clear = useCallback(() => { setError(null); }, []);
  return { run, pending, error, clear };
};

/** What a delegation covers, each as a person reads it. */
const useDelegationWords = () => {
  const { t } = useTranslation(NAMESPACES.delegation);
  const format = useFormat();
  /** The names a list of ids reads as, each said once, or the words for all of them when it is empty. */
  const listed = (ids: readonly string[], lookup: (id: string) => string, every: string): string => (ids.length === 0 ? every : format.names([...new Set(ids.map(lookup))]));
  const nameOf = useRepresentativeName();
  const says = useChangeWords();
  const names = useDelegationNames();
  return {
    who: (delegation: Delegation) => nameOf(delegation.representative),
    projects: (delegation: Delegation) => listed(delegation.projects, names.projectName, t("form.everyProject")),
    actions: (delegation: Delegation) => {
      if (!makesChanges(delegation.level)) return t("list.noChange");
      if (delegation.actions.length === 0) return t(delegation.decisions ? "list.everyChange" : "list.everyChangeButDecisions");
      // An answer it names and may not give is no change it can make.
      const allowed = delegation.actions.filter((key) => delegation.decisions || !answersDecisions([key]));
      return listed(allowed, (key) => says(key, t("form.otherChange", { name: key })), t("list.noChange"));
    },
    level: (delegation: Delegation) => (delegation.irreversible && actsAlone(delegation.level) ? t("list.alsoIrreversible", { level: t(`levels.${delegation.level}.name`) }) : t(`levels.${delegation.level}.name`)),
    sessions: (delegation: Delegation) => !makesChanges(delegation.level) ? t("list.noChange") : listed(delegation.sessions, (id) => names.sessionTitle(id), t("form.everySession")),
    until: (delegation: Delegation) => {
      if (delegation.conversation !== null) return t("list.withConversation", { title: names.sessionTitle(delegation.conversation) });
      return delegation.until === null ? t("list.untilRevoked") : t("list.until", { at: format.dateTime(delegation.until) });
    },
    revoked: (delegation: Delegation) => t("list.revokedAt", { at: format.dateTime(delegation.revokedAt) }),
  };
};

type Words = ReturnType<typeof useDelegationWords>;

const STANDINGS = Object.values(DELEGATION_STANDINGS);
const standsNow = (delegation: Delegation) => standingOf(delegation, new Date());

const DelegationStanding = ({ delegation, words }: Readonly<{ delegation: Delegation; words: Words }>) => {
  const { t } = useTranslation(NAMESPACES.delegation);
  const standing = standsNow(delegation);
  return <Badge color={standing === DELEGATION_STANDINGS.active ? "teal" : "gray"}>{standing === DELEGATION_STANDINGS.revoked ? words.revoked(delegation) : t(`list.standings.${standing}`)}</Badge>;
};

/** What revoking a delegation takes away, so of two for the same character the right one goes. */
const RevokeNote = ({ delegation, words }: Readonly<{ delegation: Delegation; words: Words }>) => {
  const { t } = useTranslation(NAMESPACES.delegation);
  return (
    <Stack gap={4}>
      <span>{t("list.projects", { list: words.projects(delegation) })}</span>
      <span>{t("list.actions", { list: words.actions(delegation) })}</span>
      <span>{t("actions.revokeBody")}</span>
    </Stack>
  );
};

/** What a person can do with a delegation in force, the same on its card and in its row. */
const DelegationActions = ({ delegation, words, onEdit }: Readonly<{ delegation: Delegation; words: Words; onEdit: (delegation: Delegation) => void }>) => {
  const { t } = useTranslation(NAMESPACES.delegation);
  const revoke = usePersonCall();
  const name = words.who(delegation);
  if (standsNow(delegation) !== DELEGATION_STANDINGS.active) return null;
  return (
    <Stack gap={4}>
      <Group gap="xs" wrap="nowrap">
        <Button size="compact-xs" variant="light" leftSection={<IconPencil size={14} />} aria-label={t("actions.changeOf", { name })} onClick={() => { onEdit(delegation); }}>
          {t("actions.change")}
        </Button>
        <ConfirmButton size="compact-xs" variant="subtle" loading={revoke.pending} label={t("actions.revoke")} aria-label={t("actions.revokeOf", { name })} body={<RevokeNote delegation={delegation} words={words} />} onConfirm={() => { void revoke.run("delegation.revoke", { id: delegation.id }); }} />
      </Group>
      {revoke.error !== null && <StateView state={{ kind: "failed", message: revoke.error }} />}
    </Stack>
  );
};

const DelegationCard = ({ delegation, words, onEdit }: Readonly<{ delegation: Delegation; words: Words; onEdit: (delegation: Delegation) => void }>) => {
  const { t } = useTranslation(NAMESPACES.delegation);
  const name = words.who(delegation);
  return (
    <Stack gap={6} data-testid="delegation" data-delegation={delegation.id} data-standing={standsNow(delegation)}>
      <Group gap="xs" justify="space-between">
        <Text fw={600} size="sm">
          {name}
        </Text>
        <DelegationStanding delegation={delegation} words={words} />
      </Group>
      <Group>
        <Badge>{words.level(delegation)}</Badge>
      </Group>
      <Text size="xs">{t("list.projects", { list: words.projects(delegation) })}</Text>
      <Text size="xs">{t("list.actions", { list: words.actions(delegation) })}</Text>
      <Text size="xs">{t("list.sessions", { list: words.sessions(delegation) })}</Text>
      <Text size="xs" c="dimmed">
        {words.until(delegation)}
      </Text>
      <DelegationActions delegation={delegation} words={words} onEdit={onEdit} />
    </Stack>
  );
};

const delegationColumns = (t: TFunction<typeof NAMESPACES.delegation>, actions: string, shared: ListColumns, words: Words, onEdit: (delegation: Delegation) => void): ColumnInput<Delegation>[] => [
  { key: "who", header: t("list.columns.who"), sortable: true, sortValue: words.who, accessor: words.who },
  { key: "level", header: t("list.columns.level"), sortable: true, sortValue: (delegation) => delegation.level, accessor: (delegation) => <Badge>{words.level(delegation)}</Badge> },
  { key: "projects", header: t("list.columns.projects"), sortable: true, sortValue: words.projects, accessor: words.projects },
  { key: "covers", header: t("list.columns.actions"), sortable: true, sortValue: words.actions, accessor: words.actions },
  { key: "sessions", header: t("list.columns.sessions"), sortable: true, sortValue: words.sessions, accessor: words.sessions },
  { key: "until", header: t("list.columns.until"), sortable: true, sortValue: (delegation) => delegation.until ?? null, accessor: words.until },
  {
    key: "standing",
    header: t("list.columns.standing"),
    sortable: true,
    sortValue: standsNow,
    filter: { type: "select", external: true, options: STANDINGS.map((standing) => ({ value: standing, label: t(`list.standings.${standing}`) })), getValue: standsNow },
    accessor: (delegation) => <DelegationStanding delegation={delegation} words={words} />,
  },
  shared.created({ at: (delegation) => delegation.createdAt }),
  { key: "actions", header: actions, accessor: (delegation) => <DelegationActions delegation={delegation} words={words} onEdit={onEdit} /> },
];

type Editing = { readonly kind: "grant" } | { readonly kind: "change"; readonly delegation: Delegation };

/**
 * What the person lets a representative do for them: grant, change and revoke delegations, each
 * by their own click, and see what agents did, with who stood behind each call. Nothing here is
 * needed to work by hand: with no delegation, every agent's write waits for the person.
 */
export const DelegationsPage = () => {
  const { t } = useTranslation(NAMESPACES.delegation);
  const { t: tCommon } = useTranslation();
  const trail = useSettingsTrail("delegations");
  const delegations = useDelegations();
  const changes = useDelegationChanges();
  const save = usePersonCall();
  const [editing, setEditing] = useState<Editing | null>(null);
  const list = delegations.data?.delegations;
  useDelegationActions(list, changes);
  const words = useDelegationWords();
  // One that ends while the page is open is shown as ended.
  const minute = useNow(true, MINUTE_MS);
  const { setTyped, done, close, question } = useUnsaved(() => {
    setEditing(null);
    save.clear();
  });
  const onEdit = useCallback((delegation: Delegation) => { setEditing({ kind: "change", delegation }); }, []);
  const shared = useListColumns();
  const columns = useMemo(() => delegationColumns(t, tCommon("columns.actions"), shared, words, onEdit), [t, tCommon, shared, words, onEdit]);
  const card = useCallback((delegation: Delegation) => <DelegationCard delegation={delegation} words={words} onEdit={onEdit} />, [words, onEdit]);
  // The ones in force come first; one that ended or was revoked stays listed for what it once allowed.
  const rows = useMemo(() => [...(list ?? [])].sort((left, right) => Number(standsNow(left) !== DELEGATION_STANDINGS.active) - Number(standsNow(right) !== DELEGATION_STANDINGS.active)), [list, minute]);
  const submit = (draft: DelegationDraft): Promise<boolean> => {
    if (editing === null) return Promise.resolve(false);
    return editing.kind === "grant" ? save.run("delegation.grant", { ...grantOf(draft) }) : save.run("delegation.change", { id: editing.delegation.id, ...changeOf(editing.delegation, draft) });
  };
  return (
    <Stack gap="lg">
      <PageHeading name={t("title")} trail={trail} />
      <PagePrimary label={t("actions.grantNew")} onClick={() => { setEditing({ kind: "grant" }); }} />
      <Text size="sm">{t("intro")}</Text>
      <QueryState isPending={delegations.isPending} error={delegations.error} hasData={list !== undefined} onRetry={() => void delegations.refetch()}>
        {list !== undefined &&
          (rows.length === 0 ? (
            <StateView state={{ kind: "empty", icon: IconShieldCheck, title: t("list.emptyTitle"), message: t("list.empty"), action: { label: t("actions.grantNew"), onClick: () => { setEditing({ kind: "grant" }); } } }} />
          ) : (
            <CatalogTable<Delegation> tableId="delegations" label={t("list.label")} rows={rows} rowKey={(delegation) => delegation.id} columns={columns} card={card} />
          ))}
      </QueryState>
      <Section title={t("history.label")}>
        <CallHistory />
      </Section>
      <Dialog opened={editing !== null} onClose={close} title={editing?.kind === "change" ? t("actions.changeOf", { name: words.who(editing.delegation) }) : t("actions.grantNew")} size="lg">
        {editing !== null && (
          <DelegationForm
            initial={editing.kind === "change" ? draftOf(editing.delegation) : EMPTY_DRAFT}
            granting={editing.kind === "grant"}
            busy={save.pending}
            problem={save.error !== null && <StateView state={{ kind: "failed", message: save.error }} />}
            onTyped={setTyped}
            onSave={submit}
            onSaved={done}
            onCancel={close}
          />
        )}
      </Dialog>
      {question}
    </Stack>
  );
};
