import type { Catalog, CatalogEntry, CatalogScope, CatalogSource } from "@contracts/catalogs";
import { CATALOG_SCOPES, CATALOG_SOURCES } from "@contracts/catalogs";
import { NAMESPACES } from "@core/constants";
import { classNames } from "@core/class-names";
import { REMOVES } from "@core/theme";
import { ActionIcon, Badge, Button, Group, Menu, Paper, Stack, Text, ThemeIcon, Title, UnstyledButton } from "@mantine/core";
import { hidingKey, hidingStep } from "@shared/catalogs/hiding";
import { SourceBadge } from "@shared/catalogs/SourceBadge";
import { COLOUR_FACT, isFactChoice, useFactWords } from "@shared/catalogs/words";
import { InlineText } from "@shared/markdown/InlineText";
import { OpenArrow } from "@shared/ui/reading-arrows";
import surfaces from "@shared/ui/surfaces.module.css";
import { IconArrowDown, IconArrowUp, IconClipboardPlus, IconDots, IconFolder } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import classes from "./catalogs.module.css";
import type { Ask } from "./change";
import { withoutEnding } from "./EntryView";
import { kindColour, kindIcon, ownColour, typicalHours } from "./kinds";
import type { FolderNode } from "./tree";
import { entriesUnder } from "./tree";

const ICON = 16;

/** How a list of entries is ordered: as a person put them, where the catalog has such an order, by title, or by where each comes from, then title. */
export const SORTS = ["order", "name", "source"] as const;
export type Sort = (typeof SORTS)[number];
const SOURCE_ORDER: readonly CatalogSource[] = [CATALOG_SOURCES.person, CATALOG_SOURCES.team, CATALOG_SOURCES.folder, CATALOG_SOURCES.shipped];
const sorted = (entries: readonly CatalogEntry[], sort: Sort): readonly CatalogEntry[] =>
  sort === "order" ? entries : entries.toSorted((left, right) => (sort === "source" ? SOURCE_ORDER.indexOf(left.source) - SOURCE_ORDER.indexOf(right.source) : 0) || left.title.localeCompare(right.title));

/** Moves the entry at a key past the one shown before or after it, whose key is `past`. */
export type MoveEntry = (key: string, past: string) => void;

/** The scope that can rename, move or delete a folder: one the team or the person holds and Nightshift does not ship. */
const folderScope = (heldBy: readonly CatalogSource[]): CatalogScope | null => {
  if (heldBy.includes(CATALOG_SOURCES.shipped) || heldBy.includes(CATALOG_SOURCES.folder)) return null;
  if (heldBy.includes(CATALOG_SOURCES.team)) return CATALOG_SCOPES.team;
  return heldBy.includes(CATALOG_SOURCES.person) ? CATALOG_SCOPES.person : null;
};

/**
 * One entry as a card: its kind, what it is for, when to use it, what Nightshift reads from it and
 * where it comes from, with the action that uses it. The title is the card's button.
 */
const EntryCard = ({ catalog, entry, place, onOpen, onAsk, onMove }: Readonly<{ catalog: Catalog; entry: CatalogEntry; place: { readonly before: string | undefined; readonly after: string | undefined }; onOpen: (catalog: string, key: string) => void; onAsk: (catalog: string, ask: Ask) => void; onMove?: MoveEntry | undefined }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const words = useFactWords();
  const KindIcon = kindIcon(catalog.name);
  const hours = typicalHours(entry.when);
  return (
    <Paper component="article" className={classes.card} data-hidden={entry.hiddenFor.length > 0} data-testid="catalog-card" data-key={entry.key} onClick={() => { onOpen(catalog.name, entry.key); }}>
      <Group gap="sm" wrap="nowrap" align="flex-start">
        <ThemeIcon size={34} radius="md" variant="light" color={ownColour(entry) ?? kindColour(catalog.name)} aria-hidden>
          <KindIcon size={18} />
        </ThemeIcon>
        <Stack gap={2} style={{ flex: 1, minWidth: 0 }}>
          <Group gap="xs" wrap="nowrap" justify="space-between" align="flex-start">
            <UnstyledButton dir="auto" className={classes.cardTitle} onClick={(event) => { event.stopPropagation(); onOpen(catalog.name, entry.key); }} aria-label={t("card.open", { title: entry.title })}>
              <InlineText text={entry.title} />
            </UnstyledButton>
            {/* Most entries ship with Nightshift; a card says where one comes from only when it does not. */}
            {entry.source !== CATALOG_SOURCES.shipped && <SourceBadge entry={entry} />}
          </Group>
          {entry.description !== "" && (
            <Text size="sm" c="dimmed" lineClamp={2} dir="auto">
              <InlineText text={withoutEnding(entry)} />
            </Text>
          )}
        </Stack>
      </Group>
      {entry.when !== "" && (
        <Text size="sm" lineClamp={3} className={classes.when} dir="auto">
          <InlineText text={entry.when} />
        </Text>
      )}
      <Group gap={6} wrap="wrap" className={classes.cardFoot}>
        {/* The card wears its colour, so it does not name it too. */}
        {entry.facts.filter((fact) => fact.name !== COLOUR_FACT).map((fact) => (
          <Badge key={fact.name} size="sm" variant="light" color="gray" tt="none">
            {isFactChoice(fact.value) ? words.value(fact.value) : <>{words.name(fact.name)}: <bdi>{fact.value}</bdi></>}
          </Badge>
        ))}
        {hours !== null && (
          <Badge size="sm" variant="light" color="gray" tt="none">
            {t("card.hours", { hours })}
          </Badge>
        )}
        {entry.hiddenFor.map((scope) => (
          <Badge key={scope} size="sm" variant="outline" color="orange" tt="none">
            {t(`hiddenFor.${scope}`)}
          </Badge>
        ))}
        {onMove !== undefined && (
          <Group gap={2} ms="auto" wrap="nowrap" onClick={(event) => { event.stopPropagation(); }}>
            <ActionIcon variant="subtle" color="gray" disabled={place.before === undefined} aria-label={t("card.earlier", { title: entry.title })} onClick={() => { if (place.before !== undefined) onMove(entry.key, place.before); }}>
              <IconArrowUp size={ICON} />
            </ActionIcon>
            <ActionIcon variant="subtle" color="gray" disabled={place.after === undefined} aria-label={t("card.later", { title: entry.title })} onClick={() => { if (place.after !== undefined) onMove(entry.key, place.after); }}>
              <IconArrowDown size={ICON} />
            </ActionIcon>
          </Group>
        )}
        {catalog.ready && (
          <Button size="compact-sm" variant="light" ms="auto" leftSection={<IconClipboardPlus size={14} />} onClick={(event) => { event.stopPropagation(); onAsk(catalog.name, { kind: "use", entry }); }}>
            {t("card.use")}
          </Button>
        )}
      </Group>
    </Paper>
  );
};

/** Cards in a grid that fills the width it has. */
export const CardGrid = ({ catalog, entries, sort, onOpen, onAsk, onMove }: Readonly<{ catalog: Catalog; entries: readonly CatalogEntry[]; sort: Sort; onOpen: (catalog: string, key: string) => void; onAsk: (catalog: string, ask: Ask) => void; onMove?: MoveEntry | undefined }>) => (
  <div className={classes.grid}>
    {sorted(entries, sort).map((entry, index, all) => (
      <EntryCard key={entry.key} catalog={catalog} entry={entry} place={{ before: all[index - 1]?.key, after: all[index + 1]?.key }} onOpen={onOpen} onAsk={onAsk} onMove={onMove} />
    ))}
  </div>
);

interface FolderProps {
  readonly catalog: Catalog;
  readonly node: FolderNode;
  readonly depth: number;
  readonly sort: Sort;
  readonly folded: (key: string) => boolean;
  readonly onToggle: (key: string) => void;
  readonly onOpen: (catalog: string, key: string) => void;
  readonly onAsk: (catalog: string, ask: Ask) => void;
  readonly onHide: (key: string, scope: CatalogScope, hide: boolean) => void;
  /** Moves an entry one place, in a catalog whose order a person sets. */
  readonly onMove?: MoveEntry | undefined;
  /** The folders this page can write. */
  readonly scopes: readonly CatalogScope[];
}

/** One folder as a section of the page: its name, what it is for and how much it holds, then its cards and its own folders. */
const FolderSection = ({ catalog, node, depth, sort, folded, onToggle, onOpen, onAsk, onHide, onMove, scopes }: Readonly<FolderProps>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const group = node.group;
  const open = !folded(node.key);
  const scope = group === null ? null : folderScope(group.heldBy);
  const title = group?.title ?? node.key;
  const count = entriesUnder(node).length;
  const ask = (made: Ask) => { onAsk(catalog.name, made); };
  return (
    <section className={classes.folder} data-depth={depth} data-testid="catalog-folder" data-key={node.key}>
      <Group gap="xs" wrap="nowrap" className={classNames(classes.folderHead, surfaces.glass)}>
        <UnstyledButton onClick={() => { onToggle(node.key); }} aria-expanded={open} className={classes.folderToggle} data-testid="folder-toggle">
          <Group gap="xs" wrap="nowrap">
            <OpenArrow open={open} size={ICON} />
            <IconFolder size={ICON} color="var(--mantine-primary-color-filled)" />
            <Title order={depth === 0 ? 3 : 4} size={depth === 0 ? "h5" : "h6"}>
              {title}
            </Title>
            <Badge size="sm" variant="light" color="gray" tt="none">
              {t("count", { count })}
            </Badge>
            {(group?.hiddenFor ?? []).map((hiddenScope) => (
              <Badge key={hiddenScope} size="sm" variant="outline" color="orange" tt="none">
                {t(`hiddenFor.${hiddenScope}`)}
              </Badge>
            ))}
          </Group>
          {group !== null && group.description !== "" && (
            <Text size="sm" c="dimmed" dir="auto" className={classes.folderAbout}>
              {group.description}
            </Text>
          )}
        </UnstyledButton>
        <Menu position="bottom-end" withinPortal>
          <Menu.Target>
            <ActionIcon variant="subtle" color="gray" aria-label={t("folder.actions", { title })}>
              <IconDots size={ICON} />
            </ActionIcon>
          </Menu.Target>
          <Menu.Dropdown>
            <Menu.Item onClick={() => { ask({ kind: "newEntry", inside: node.key }); }}>{t("folder.newInside")}</Menu.Item>
            <Menu.Item onClick={() => { ask({ kind: "newFolder", inside: node.key }); }}>{t("folder.newFolderInside")}</Menu.Item>
            {group !== null && scope !== null && <Menu.Item onClick={() => { ask({ kind: "moveFolder", group, scope }); }}>{t("folder.rename")}</Menu.Item>}
            {scopes.map((hideScope) => {
              const hidden = group?.hiddenFor.includes(hideScope) ?? false;
              const hiding = hidden ? hidingKey(catalog, node.key, hideScope) : node.key;
              const step = hidingStep(hidden, hiding, node.key);
              return (
                <Menu.Item key={hideScope} onClick={() => { onHide(hiding, hideScope, !hidden); }}>
                  {t(step === "showFolder" ? "entry.showFolder" : `folder.${step}`)}: {t(`scopes.${hideScope}`)}
                </Menu.Item>
              );
            })}
            {group !== null && scope !== null && (
              <Menu.Item color={REMOVES} onClick={() => { ask({ kind: "deleteFolder", group, scope }); }}>
                {t("folder.delete")}
              </Menu.Item>
            )}
            {scope === null && <Menu.Label maw={260}>{t("folder.shippedNote")}</Menu.Label>}
          </Menu.Dropdown>
        </Menu>
      </Group>
      {open && <FolderBody catalog={catalog} node={node} depth={depth} sort={sort} folded={folded} onToggle={onToggle} onOpen={onOpen} onAsk={onAsk} onHide={onHide} onMove={onMove} scopes={scopes} />}
    </section>
  );
};

/** Whether a folder that ships with Nightshift holds one entry and nothing else: its card says all there is, so it needs no section of its own. */
const standsAlone = (node: FolderNode): boolean => node.entries.length === 1 && node.folders.length === 0 && node.group !== null && node.group.hiddenFor.length === 0 && folderScope(node.group.heldBy) === null;

/** What a folder holds: its entries as cards, then its own folders as sections. */
export const FolderBody = ({ node, ...rest }: Readonly<FolderProps>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  if (node.entries.length === 0 && node.folders.length === 0) {
    return (
      <Text size="sm" c="dimmed">
        {t("filter.empty")}
      </Text>
    );
  }
  const cards = [...node.entries, ...node.folders.filter(standsAlone).flatMap((child) => child.entries)];
  return (
    <Stack gap="md">
      {cards.length > 0 && <CardGrid catalog={rest.catalog} entries={cards} sort={rest.sort} onOpen={rest.onOpen} onAsk={rest.onAsk} onMove={rest.onMove} />}
      {node.folders.filter((child) => !standsAlone(child)).map((child) => (
        <FolderSection key={child.key} {...rest} node={child} depth={rest.depth + 1} />
      ))}
    </Stack>
  );
};
