import type { Catalog, CatalogEntry } from "@contracts/catalogs";
import { classNames } from "@core/class-names";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Group, Modal, Skeleton, Stack, Text, ThemeIcon, Title, UnstyledButton } from "@mantine/core";
import { type BlockContext, Blocks } from "@shared/markdown/Blocks";
import { InlineText } from "@shared/markdown/InlineText";
import { parseBlocks } from "@shared/markdown/parse";
import { IconChevronLeft, IconChevronRight, IconX } from "@tabler/icons-react";
import { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import { useCatalogEntry } from "./api";
import classes from "./carousel.module.css";
import type { Ask, CatalogsT } from "./ChangeDialog";
import { EntryView, SourceBadge, withoutEnding } from "./EntryView";
import { type EntryExample, exampleOf } from "./example";
import { kindColour, kindIcon } from "./kinds";
import type { CatalogPlace } from "./tree";
import { useCatalogTitle } from "./words";

/** How many slides on each side of the one shown read their entry, so a step lands on a drawn picture. */
const NEARBY = 1;

/** Record text read as prose: a line wrapped in its source flows on. */
const PROSE: BlockContext = { softBreaks: true };

/** One entry's picture: what it gives once it is used, framed like a screenshot of the result. */
const Slide = ({ place, catalog, entry, near, active, onPick }: Readonly<{ place: CatalogPlace; catalog: Catalog; entry: CatalogEntry; near: boolean; active: boolean; onPick: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const Icon = kindIcon(catalog.name);
  return (
    <UnstyledButton
      className={classNames(classes.slide, active ? classes.active : undefined)}
      onClick={onPick}
      aria-current={active ? "true" : undefined}
      aria-label={t("carousel.show", { title: entry.title })}
      tabIndex={active ? -1 : 0}
      data-testid="carousel-slide"
      data-key={entry.key}
    >
      <div className={classes.frame}>
        <div className={classes.frameBar} aria-hidden>
          <span />
          <span />
          <span />
        </div>
        <div className={classes.stage}>{near ? <Picture place={place} catalog={catalog} entryKey={entry.key} /> : null}</div>
      </div>
      <Group gap="sm" wrap="nowrap" align="flex-start" className={classes.caption}>
        <ThemeIcon size={30} radius="md" variant="light" color={kindColour(catalog.name)} aria-hidden>
          <Icon size={16} />
        </ThemeIcon>
        <Stack gap={2} style={{ flex: 1, minWidth: 0 }}>
          <Group gap="xs" wrap="nowrap" justify="space-between">
            <Text fw={600} size="sm" lineClamp={1} dir="auto">
              <InlineText text={entry.title} />
            </Text>
            <SourceBadge entry={entry} />
          </Group>
          {entry.description !== "" && (
            <Text size="xs" c="dimmed" lineClamp={2} dir="auto">
              <InlineText text={withoutEnding(entry)} />
            </Text>
          )}
        </Stack>
      </Group>
    </UnstyledButton>
  );
};

/** The label over a picture: what part of the entry it shows. */
const labelOf = (t: CatalogsT, example: EntryExample): string => {
  switch (example.kind) {
    case "example":
      return t("carousel.example");
    case "item":
      return t("entry.preview");
    case "section":
      return example.heading;
  }
};

/** The example an entry carries, read from its text once its slide is near. */
const Picture = ({ place, catalog, entryKey }: Readonly<{ place: CatalogPlace; catalog: Catalog; entryKey: string }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const detail = useCatalogEntry(place, catalog.name, entryKey);
  if (detail.data === undefined) return <Skeleton height="100%" radius="md" />;
  const example = exampleOf(detail.data.text, catalog);
  if (example === null) return <Text size="sm" c="dimmed">{t("carousel.noExample")}</Text>;
  return (
    <Stack gap={6}>
      <Text size="xs" c="dimmed" fw={600} tt="uppercase">
        {labelOf(t, example)}
      </Text>
      <Blocks blocks={parseBlocks(example.markdown)} context={PROSE} />
    </Stack>
  );
};

/** How far an arrow key moves along the strip: one slide forward or back in the page's own direction, else none. */
const stepOf = (key: string, rightToLeft: boolean): number => {
  const forward = rightToLeft ? -1 : 1;
  if (key === "ArrowRight") return forward;
  if (key === "ArrowLeft") return -forward;
  return 0;
};

/**
 * The entries of one list as a strip of pictures, the one in hand in the middle with its neighbours
 * beside it. Arrow keys, the side slides and the buttons move along it; under the strip the entry in
 * hand reads in full with every action it takes.
 */
export const EntryCarousel = ({
  place,
  catalog,
  entries,
  openKey,
  onOpen,
  onAsk,
}: Readonly<{ place: CatalogPlace; catalog: Catalog | undefined; entries: readonly CatalogEntry[]; openKey: string | null; onOpen: (key: string | null) => void; onAsk: (ask: Ask) => void }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const index = entries.findIndex((entry) => entry.key === openKey);
  const shown = entries[index];
  const open = catalog !== undefined && shown !== undefined;
  const step = (by: number) => {
    const next = entries[index + by];
    if (next !== undefined) onOpen(next.key);
  };
  // While the strip is open the arrows move along it, unless the person is typing in the entry below it.
  useEffect(() => {
    if (!open) return undefined;
    const onKey = (event: KeyboardEvent) => {
      if (event.target instanceof HTMLElement && event.target.closest("input, textarea, select, [contenteditable=true]") !== null) return;
      const by = stepOf(event.key, document.documentElement.dir === "rtl");
      const next = entries[index + by];
      if (by !== 0 && next !== undefined) onOpen(next.key);
    };
    window.addEventListener("keydown", onKey);
    return () => { window.removeEventListener("keydown", onKey); };
  }, [open, entries, index, onOpen]);
  // The slide in hand moves to the middle of the strip: straight there when the strip first draws, gliding on every step after.
  const track = useRef<HTMLDivElement>(null);
  const placed = useRef(false);
  useEffect(() => {
    if (!open) {
      placed.current = false;
      return undefined;
    }
    const frame = requestAnimationFrame(() => {
      const strip = track.current;
      const slide = strip?.children[index];
      if (strip === null || !(slide instanceof HTMLElement)) return;
      strip.style.scrollBehavior = placed.current ? "" : "auto";
      strip.scrollLeft = slide.offsetLeft - (strip.clientWidth - slide.offsetWidth) / 2;
      strip.style.scrollBehavior = "";
      placed.current = true;
    });
    return () => { cancelAnimationFrame(frame); };
  }, [open, index]);
  const nameOf = useCatalogTitle();
  const title = catalog === undefined ? "" : nameOf(catalog.name);
  return (
    <Modal opened={open} onClose={() => { onOpen(null); }} fullScreen withCloseButton={false} padding={0} data-testid="entry-carousel">
      {open && (
        <section className={classes.page} aria-roledescription="carousel" aria-label={title}>
          <Group justify="space-between" className={classes.top}>
            <Title order={2} size="h5">
              {title}
            </Title>
            <Group gap="xs">
              <Text size="sm" c="dimmed">
                <span data-testid="carousel-position">{t("carousel.position", { index: index + 1, count: entries.length })}</span>
              </Text>
              <ActionIcon variant="subtle" onClick={() => { step(-1); }} disabled={index <= 0} aria-label={t("carousel.previous")}>
                <IconChevronLeft size={18} className={classes.flip} />
              </ActionIcon>
              <ActionIcon variant="subtle" onClick={() => { step(1); }} disabled={index >= entries.length - 1} aria-label={t("carousel.next")}>
                <IconChevronRight size={18} className={classes.flip} />
              </ActionIcon>
              <ActionIcon variant="subtle" onClick={() => { onOpen(null); }} aria-label={t("carousel.close")} data-autofocus>
                <IconX size={18} />
              </ActionIcon>
            </Group>
          </Group>
          <div ref={track} className={classes.track}>
            {entries.map((entry, at) => (
              <Slide key={entry.key} place={place} catalog={catalog} entry={entry} near={Math.abs(at - index) <= NEARBY} active={at === index} onPick={() => { onOpen(entry.key); }} />
            ))}
          </div>
          <div className={classes.details}>
            <EntryView key={shown.key} place={place} catalog={catalog} entryKey={shown.key} onAsk={onAsk} captioned />
          </div>
        </section>
      )}
    </Modal>
  );
};
