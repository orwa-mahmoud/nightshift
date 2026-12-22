import type { Catalog, CatalogEntry, CatalogScope } from "@contracts/catalogs";
import { CATALOG_ACTIONS } from "@contracts/catalogs";
import { SESSION_PURPOSES } from "@contracts/chat";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Alert, Anchor, Badge, Button, Group, Menu, Select, Stack, Text, ThemeIcon } from "@mantine/core";
import { pluginHost, useAgents } from "@shared/agents/use-agents";
import { sendMessage, startSession } from "@shared/chat/api";
import { useCatalogChange, useCatalogEntry } from "@shared/catalogs/api";
import { EntryForm } from "@shared/catalogs/EntryForm";
import { EntryProblems } from "@shared/catalogs/Problems";
import { Refusal } from "@shared/catalogs/Refusal";
import { type CatalogPlace, scopeOf, scopesFor } from "@shared/catalogs/scopes";
import { AGENT_SECTION, fencedBlock, splitHeading, splitSections } from "@shared/catalogs/sections";
import { SourceBadge } from "@shared/catalogs/SourceBadge";
import { isFactChoice, useFactWords } from "@shared/catalogs/words";
import { useChatPanel } from "@shared/chat/panel";
import { type BlockContext, Blocks } from "@shared/markdown/Blocks";
import { parseBlocks } from "@shared/markdown/parse";
import { projectTabPath } from "@shared/project-tabs";
import { useProjects } from "@shared/projects/use-projects";
import { PROJECT_SETTINGS, useRuleSettings, useSetRuleSetting } from "@shared/settings/rules";
import { PathText } from "@shared/ui/PathText";
import { QueryState } from "@shared/ui/QueryState";
import { IconClipboardPlus, IconCopy, IconDots, IconEye, IconEyeOff, IconFolderSymlink, IconPencil, IconSparkles, IconTrash } from "@tabler/icons-react";
import { useMutation } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import type { Ask } from "./ChangeDialog";
import classes from "./catalogs.module.css";
import { kindColour, kindIcon, ownColour } from "./kinds";

const ICON = 14;

/** The words at the start of a description that repeat the ending its facts already show, as in `finite — …`. */
const ENDING_LEAD = /^(finite|open-ended)\s+—\s+/i;

/** What an entry is for, without an ending the badge beside it already says. */
export const withoutEnding = (entry: Pick<CatalogEntry, "description" | "facts">): string =>
  entry.facts.some((fact) => fact.name === "ending") ? entry.description.replace(ENDING_LEAD, "") : entry.description;

/** Catalog entries are wrapped in their source; read here, their lines flow as paragraphs. */
const PROSE: BlockContext = { softBreaks: true };

/** The picture of the entry's kind, beside its badges. */
const KindMark = ({ name, entry }: Readonly<{ name: string; entry: CatalogEntry }>) => {
  const KindIcon = kindIcon(name);
  return (
    <ThemeIcon size={40} radius="md" variant="light" color={ownColour(entry) ?? kindColour(name)} aria-hidden>
      <KindIcon size={20} />
    </ThemeIcon>
  );
};

/** The project setting that names the template every receipt follows. */
const RECEIPT_TEMPLATE = "receipts.templatePath";

/** Whether a project's receipts follow this template, and the button that makes them. */
const ReceiptUseIn = ({ projectId, location }: Readonly<{ projectId: string; location: string }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const settings = useRuleSettings(projectId, PROJECT_SETTINGS);
  const set = useSetRuleSetting(projectId, PROJECT_SETTINGS);
  const inUse = settings.data?.settings.some((setting) => setting.name === RECEIPT_TEMPLATE && setting.value === location) === true;
  return (
    <>
      <Group gap="sm">
        {inUse ? (
          <Text size="sm">{t("entry.receiptInUse")}</Text>
        ) : (
          <Button size="xs" loading={set.isPending} disabled={settings.data === undefined} onClick={() => { set.mutate({ name: RECEIPT_TEMPLATE, value: location }); }}>
            {t("entry.receiptUseIt")}
          </Button>
        )}
        <Anchor component={Link} to={projectTabPath(projectId, "settings")} size="sm">
          {t("entry.receiptSettings")}
        </Anchor>
      </Group>
      <Refusal error={settings.error ?? set.error} />
    </>
  );
};

/** Puts a receipt template in force for a project the person picks. */
const ReceiptUse = ({ location }: Readonly<{ location: string }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const projects = useProjects();
  const [picked, setPicked] = useState<string | null>(null);
  const ready = (projects.data?.projects ?? []).filter((project) => project.state === "ready");
  const projectId = picked ?? ready[0]?.id;
  if (projectId === undefined) return null;
  return (
    <Alert variant="light" color="indigo" data-testid="entry-receipt-use">
      <Stack gap="xs">
        <Text size="sm">{t("entry.receiptUse")}</Text>
        <Select label={t("entry.receiptProject")} value={projectId} onChange={setPicked} allowDeselect={false} data={ready.map((project) => ({ value: project.id, label: project.name }))} w={320} maw="100%" />
        <ReceiptUseIn key={projectId} projectId={projectId} location={location} />
      </Stack>
    </Alert>
  );
};

/**
 * The entry's text read as one page, each section under its own heading. A shift's ready item shows
 * as it lands in a plan, and a receipt template can be put in force for a project. What only the
 * agent needs is not shown.
 */
const EntrySections = ({ catalog, text, location }: Readonly<{ catalog: Catalog; text: string; location: string }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const parts = splitSections(text);
  return (
    <div className={classes.reading} data-testid="entry-text">
      {parts.intro.trim() !== "" && <Blocks blocks={parseBlocks(parts.intro)} context={PROSE} />}
      {parts.sections.filter((section) => section.heading !== AGENT_SECTION).map((section) => {
        const item = catalog.ready ? fencedBlock(section.body) : null;
        return (
          <section key={section.heading} className={classes.readingPart} data-part="section" aria-label={section.heading}>
            <Text component="h3" fw={600} m={0}>
              {item === null ? section.heading : t("entry.preview")}
            </Text>
            {item === null ? (
              <Blocks blocks={parseBlocks(section.body)} context={PROSE} />
            ) : (
              <div className={classes.preview} data-testid="entry-preview">
                <Blocks blocks={parseBlocks(item)} context={PROSE} />
              </div>
            )}
          </section>
        );
      })}
      {catalog.name === "receipts" && <ReceiptUse location={location} />}
    </div>
  );
};

interface Props {
  readonly place: CatalogPlace;
  readonly catalog: Catalog;
  readonly entryKey: string;
  /** The entry was just made, so its text opens as a form. */
  readonly fresh: boolean;
  /** Asks the page for a change that needs a question first: a move, a copy, a plan, a delete. */
  readonly onAsk: (ask: Ask) => void;
}

/**
 * One catalog entry, open: where it comes from, what Nightshift reads from it, its text laid out,
 * and everything the person can do with it. Edit turns the same view into a form.
 */
export const EntryView = ({ place, catalog, entryKey, fresh, onAsk }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const words = useFactWords();
  const detail = useCatalogEntry(place, catalog.name, entryKey);
  const send = useCatalogChange(place, catalog.name);
  const panel = useChatPanel();
  const { agents } = useAgents();
  const [editing, setEditing] = useState(fresh);
  const [notice, setNotice] = useState<"huntStarted" | "needsAgent" | null>(null);
  const hunt = useMutation({
    mutationFn: async () => {
      const host = pluginHost(agents);
      if (host === null) return "needsAgent" as const;
      // With no project the planning session asks which project the hunt is for.
      const session = await startSession({ host, purpose: SESSION_PURPOSES.plan, ...(place === null ? {} : { projectId: place }) });
      await sendMessage(session.id, t("hunt.message", { key: entryKey }));
      panel.open({ sessionId: session.id });
      return "huntStarted" as const;
    },
    onSuccess: setNotice,
  });
  const entry = detail.data?.entry;
  const own = entry === undefined ? null : scopeOf(entry.source);
  const broken = (detail.data?.problems.length ?? 0) > 0;
  const toggleHidden = (scope: CatalogScope) => {
    if (entry === undefined) return;
    send.mutate({ action: entry.hiddenFor.includes(scope) ? CATALOG_ACTIONS.show : CATALOG_ACTIONS.hide, scope, key: entry.key }, { onSuccess: () => void detail.refetch() });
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
                    {t("replaces", { sources: entry.replaced.map((source) => t(`sources.${source}`)).join(", ") })}
                  </Badge>
                )}
                {entry.hiddenFor.map((scope) => (
                  <Badge key={scope} size="xs" variant="outline" color="orange" data-testid="entry-hidden">
                    {t(`hiddenFor.${scope}`)}
                  </Badge>
                ))}
                {!editing && entry.facts.map((fact) => (
                  <Text key={fact.name} size="sm" c="dimmed" data-testid="entry-fact" data-fact={fact.name}>
                    {isFactChoice(fact.value) ? words.value(fact.value) : `${words.name(fact.name)}: ${fact.value}`}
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
                  <Button size="sm" variant="light" leftSection={<IconSparkles size={ICON} />} loading={hunt.isPending} onClick={() => { hunt.mutate(); }}>
                    {t("entry.hunt")}
                  </Button>
                </>
              )}
              <Button size="sm" variant={catalog.ready && !broken ? "default" : "light"} leftSection={<IconPencil size={ICON} />} onClick={() => { setEditing(true); }}>
                {t("entry.edit")}
              </Button>
              {/* A broken entry has nothing to copy or hide, and one Nightshift ships cannot be moved or deleted. */}
              {(!broken || own !== null) && (
                <Menu position="bottom-end" withinPortal>
                  <Menu.Target>
                    <ActionIcon variant="default" size={36} aria-label={t("entry.more", { title: entry.title })} loading={send.isPending}>
                      <IconDots size={16} />
                    </ActionIcon>
                  </Menu.Target>
                  <Menu.Dropdown>
                    {!broken && (
                      <Menu.Item leftSection={<IconCopy size={ICON} />} onClick={() => { onAsk({ kind: "copy", entry }); }}>
                        {t("entry.copy")}
                      </Menu.Item>
                    )}
                    {own !== null && (
                      <Menu.Item leftSection={<IconFolderSymlink size={ICON} />} onClick={() => { onAsk({ kind: "moveEntry", entry, scope: own }); }}>
                        {t("entry.move")}
                      </Menu.Item>
                    )}
                    {!broken && scopesFor(place).map((scope) => {
                      const hidden = entry.hiddenFor.includes(scope);
                      const HideIcon = hidden ? IconEye : IconEyeOff;
                      return (
                        <Menu.Item key={scope} leftSection={<HideIcon size={ICON} />} onClick={() => { toggleHidden(scope); }} data-testid={`entry-hide-${scope}`}>
                          {t(hidden ? "entry.show" : "entry.hide")}: {t(`scopes.${scope}`)}
                        </Menu.Item>
                      );
                    })}
                    {own !== null && (
                      <Menu.Item color="red" leftSection={<IconTrash size={ICON} />} onClick={() => { onAsk({ kind: "deleteEntry", entry }); }}>
                        {t("entry.delete")}
                      </Menu.Item>
                    )}
                  </Menu.Dropdown>
                </Menu>
              )}
            </Group>
          )}
          <Refusal error={send.error ?? hunt.error} />
          {notice !== null && (
            <Alert color={notice === "needsAgent" ? "orange" : "teal"} variant="light" role="status">
              {t(`done.${notice}`)}
            </Alert>
          )}
          {editing ? (
            <EntryForm place={place} catalog={catalog} entry={entry} text={detail.data.text} onDone={() => { setEditing(false); void detail.refetch(); }} />
          ) : (
            <>
              <EntrySections catalog={catalog} text={splitHeading(detail.data.text).after} location={entry.location} />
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
