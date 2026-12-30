import { useFormat } from "@shared/format";
import { useOpenerFocus } from "@shared/hooks/use-return-focus";
import { type Catalog, type CatalogEntry, type CatalogScope, CATALOG_ACTIONS, CATALOG_SCOPES } from "@contracts/catalogs";
import { NAMESPACES } from "@core/constants";
import { Alert, Badge, Button, Group, Stack, Text, ThemeIcon } from "@mantine/core";
import { useCatalogChange, useCatalogEntry } from "@shared/catalogs/api";
import { type EntryDraft, EntryForm } from "@shared/catalogs/EntryForm";
import { EntryProblems } from "@shared/catalogs/Problems";
import { pickOptions } from "@shared/catalogs/pick-options";
import { hidingKey } from "@shared/catalogs/hiding";
import { Refusal } from "@shared/catalogs/Refusal";
import { type CatalogPlace, scopeOf } from "@shared/catalogs/scopes";
import { splitHeading } from "@shared/catalogs/sections";
import { SourceBadge } from "@shared/catalogs/SourceBadge";
import { isFactChoice, useFactWords } from "@shared/catalogs/words";
import { PathText } from "@shared/ui/PathText";
import { QueryState } from "@shared/ui/QueryState";
import { IconArrowBackUp, IconClipboardPlus, IconPencil, IconSparkles } from "@tabler/icons-react";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { type Ask, givesBack } from "./change";
import { HuntDialog } from "./HuntDialog";
import { kindColour, kindIcon, ownColour } from "./kinds";
import { EntryMenu } from "./EntryMenu";
import { EntrySections } from "./EntrySections";

const ICON = 14;

/** The words at the start of a description that repeat the ending its facts already show, as in `finite — …`. */
const ENDING_LEAD = /^(finite|open-ended)\s+—\s+/i;

/** What an entry is for, without an ending the badge beside it already says. */
export const withoutEnding = (entry: Pick<CatalogEntry, "description" | "facts">): string =>
  entry.facts.some((fact) => fact.name === "ending") ? entry.description.replace(ENDING_LEAD, "") : entry.description;

/** The picture of the entry's kind, beside its badges. */
const KindMark = ({ name, entry }: Readonly<{ name: string; entry: CatalogEntry }>) => {
  const KindIcon = kindIcon(name);
  return (
    <ThemeIcon size={40} radius="md" variant="light" color={ownColour(entry) ?? kindColour(name)} aria-hidden>
      <KindIcon size={20} />
    </ThemeIcon>
  );
};

interface Props {
  readonly place: CatalogPlace;
  readonly catalog: Catalog;
  /** Every catalog the page read, which a profile picks its parts from. */
  readonly catalogs: readonly Catalog[];
  readonly entryKey: string;
  /** The entry was just made, so its text opens as a form. */
  readonly fresh: boolean;
  /** Asks the page for a change that needs a question first: a move, a copy, a plan, a delete. */
  readonly onAsk: (ask: Ask) => void;
  /** What just became of the entry, such as the plan that took its item. */
  readonly notice: ReactNode;
  /** What was typed into its form and not saved, which the form opens with again. */
  readonly kept: EntryDraft | null;
  readonly onTyped: (draft: EntryDraft | null) => void;
}

/**
 * One catalog entry, open: where it comes from, what Nightshift reads from it, its text laid out,
 * and everything the person can do with it. Edit turns the same view into a form.
 */
export const EntryView = ({ place, catalog, catalogs, entryKey, fresh, onAsk, notice, kept, onTyped }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const format = useFormat();
  const words = useFactWords();
  const detail = useCatalogEntry(place, catalog.name, entryKey);
  const send = useCatalogChange(place, catalog.name);
  const [editing, setEditing] = useState(fresh || kept !== null);
  const editButton = useOpenerFocus(editing);
  const [hunting, setHunting] = useState(false);
  const [huntStarted, setHuntStarted] = useState(false);
  const entry = detail.data?.entry;
  const own = entry === undefined ? null : scopeOf(entry.source);
  const broken = (detail.data?.problems.length ?? 0) > 0;
  const toggleHidden = (scope: CatalogScope) => {
    if (entry === undefined) return;
    send.mutate(entry.hiddenFor.includes(scope) ? { action: CATALOG_ACTIONS.show, scope, key: hidingKey(catalog, entry.key, scope) } : { action: CATALOG_ACTIONS.hide, scope, key: entry.key }, { onSuccess: () => void detail.refetch() });
  };

  return (
    <QueryState isPending={detail.isPending} error={detail.error} hasData={detail.data !== undefined} onRetry={() => void detail.refetch()} failureMessage={t("entry.failed")}>
      {entry !== undefined && detail.data !== undefined && (
        <Stack gap="md" data-testid="catalog-entry" data-key={entry.key}>
          <Group gap="md" wrap="nowrap" align="flex-start">
            <KindMark name={catalog.name} entry={entry} />
            <Stack gap={6} miw={0}>
              {entry.description !== "" && <Text size="md" dir="auto">{withoutEnding(entry)}</Text>}
              <Group gap="xs" wrap="wrap">
                <SourceBadge entry={entry} />
                {entry.replaced.length > 0 && (
                  <Badge size="xs" variant="outline" color="gray">
                    {t("replaces", { sources: format.names(entry.replaced.map((source) => t(`sources.${source}`))) })}
                  </Badge>
                )}
                {entry.hiddenFor.map((scope) => (
                  <Badge key={scope} size="xs" variant="outline" color="orange" data-testid="entry-hidden">
                    {t(`hiddenFor.${scope}`)}
                  </Badge>
                ))}
                {!editing && entry.facts.map((fact) => (
                  <Text key={fact.name} size="sm" c="dimmed" data-testid="entry-fact" data-fact={fact.name}>
                    {isFactChoice(fact.value) ? words.value(fact.value) : <>{words.name(fact.name)}: <bdi>{fact.value}</bdi></>}
                  </Text>
                ))}
              </Group>
            </Stack>
          </Group>
          <EntryProblems problems={detail.data.problems} />
          {!editing && (
            <Group gap="xs" wrap="wrap" data-testid="entry-actions">
              {catalog.ready && !broken && (
                <>
                  <Button size="sm" leftSection={<IconClipboardPlus size={ICON} />} onClick={() => { onAsk({ kind: "use", entry }); }}>
                    {t("entry.use")}
                  </Button>
                  <Button size="sm" variant="light" leftSection={<IconSparkles size={ICON} />} onClick={() => { setHunting(true); }}>
                    {t("entry.hunt")}
                  </Button>
                </>
              )}
              <Button ref={editButton} size="sm" variant={catalog.ready && !broken ? "default" : "light"} leftSection={<IconPencil size={ICON} />} onClick={() => { setEditing(true); }}>
                {t("entry.edit")}
              </Button>
              {own === CATALOG_SCOPES.team && !broken && givesBack({ kind: "deleteEntry", entry }) && (
                <Button size="sm" variant="default" leftSection={<IconArrowBackUp size={ICON} />} onClick={() => { onAsk({ kind: "deleteEntry", entry }); }}>
                  {t("entry.giveBack")}
                </Button>
              )}
              {/* A broken entry has nothing to copy or hide, and one Nightshift ships cannot be moved or deleted. */}
              {(!broken || own !== null) && (
                <EntryMenu place={place} catalog={catalog} entry={entry} broken={broken} busy={send.isPending} onAsk={onAsk} onHide={toggleHidden} />
              )}
            </Group>
          )}
          <Refusal error={send.error} />
          {notice}
          {hunting && <HuntDialog place={place} entry={entry} onClose={() => { setHunting(false); }} onStarted={() => { setHunting(false); setHuntStarted(true); }} />}
          {huntStarted && (
            <Alert color="teal" variant="light" role="status">
              {t("hunt.started")}
            </Alert>
          )}
          {editing ? (
            <EntryForm place={place} catalog={catalog} entry={entry} text={detail.data.text} kept={kept} onTyped={onTyped} onDone={() => { setEditing(false); void detail.refetch(); }} options={(fact) => pickOptions(catalogs, fact)} />
          ) : (
            <>
              <EntrySections catalog={catalog} place={place} text={splitHeading(detail.data.text).after} location={entry.location} />
              <Group gap="xs" wrap="nowrap" c="dimmed" data-part="where">
                <Text size="xs" style={{ flex: "none" }}>
                  {t("entry.where")}:
                </Text>
                <PathText path={entry.location} size="xs" />
              </Group>
            </>
          )}
        </Stack>
      )}
    </QueryState>
  );
};
