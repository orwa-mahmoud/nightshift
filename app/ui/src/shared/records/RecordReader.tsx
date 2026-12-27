import { ActionIcon, Box, Group, Modal, Text, Tooltip, useDirection } from "@mantine/core";
import { IconArrowsMaximize, IconArrowsMinimize, IconChevronLeft, IconChevronRight, IconFileText, IconX } from "@tabler/icons-react";
import { type ReactNode, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useDialogEscape } from "@shared/hooks/use-dialog-escape";
import { useReturnFocus } from "@shared/hooks/use-return-focus";
import { classNames } from "@core/class-names";
import { InlineText } from "@shared/markdown/InlineText";
import { plainWords } from "@shared/markdown/parse";
import { recordFileUrl } from "./paths";
import { RecordFileLink } from "./RecordFileLink";
import classes from "./record-reader.module.css";

/** One record of the list a reader moves through. */
export interface RecordEntry {
  readonly key: string;
  readonly title: string;
  /** A short heading shown in place of the title, when the title is itself the record's main text. */
  readonly heading?: string;
  /** The record's file, relative to the project or to its records folder; null when it has none of its own. */
  readonly filePath: string | null;
  /** The record laid out by its parts; `full` says it fills the screen. */
  readonly render: (view: { readonly full: boolean }) => ReactNode;
}

/** How a record first opens: filling the screen, or as a dialog over the page (a short record). */
export const READER_SURFACES = { dialog: "dialog", full: "full" } as const;
export type ReaderSurface = (typeof READER_SURFACES)[keyof typeof READER_SURFACES];

interface Props {
  /** The project whose files the entries are; null for records outside a project, which open no file. */
  readonly projectId: string | null;
  /** The list the open record came from, in the order the page shows it. */
  readonly entries: readonly RecordEntry[];
  /** The open record's key; null when none is open. */
  readonly openKey: string | null;
  /** Opens another record of the list, or closes the reader with null. */
  readonly onOpen: (key: string | null) => void;
  readonly surface?: ReaderSurface | undefined;
  /** Where the focus goes on closing when the control that opened the reader has left the page. */
  readonly focusInstead?: (() => HTMLElement | null) | undefined;
  /** What stands above every record while they fill the screen, such as how many are left. */
  readonly above?: ReactNode;
  /** Where the open record is in the list, in words; left out, its place and how many there are. */
  readonly place?: string | undefined;
  /** The parts of the open record, under its title and in sight while it scrolls, in full view. */
  readonly tabs?: ReactNode;
  /** Whether the record uses the width of a large screen, for one that sets its own line lengths. */
  readonly wide?: boolean;
}

const TYPING = new Set(["INPUT", "TEXTAREA", "SELECT"]);

/** Whether a key press belongs to a field the person is typing in. */
const isTyping = (target: EventTarget | null): boolean => target instanceof HTMLElement && (TYPING.has(target.tagName) || target.isContentEditable);

/** The arrow at one side of a record, named by the record it leads to; the end of the list leaves it out of reach. */
const StepButton = ({ to, label, className, onOpen, children }: Readonly<{ to: RecordEntry | undefined; label: string; className: string | undefined; onOpen: (key: string) => void; children: ReactNode }>) => (
  <Tooltip label={to === undefined ? "" : plainWords(to.heading ?? to.title)} disabled={to === undefined} multiline maw={320}>
    <ActionIcon variant="default" className={classNames(classes.step, className)} disabled={to === undefined} aria-label={label} onClick={() => { if (to !== undefined) onOpen(to.key); }}>
      {children}
    </ActionIcon>
  </Tooltip>
);

/**
 * One record, filling the screen or open as a dialog over the page it came from. In full view
 * an arrow at each side and the left and right keys slide to the record before and after it in the
 * list it came from, the place reads "3 of 12", and Escape returns to the page. "Open the file" is one click away in every view.
 */
export const RecordReader = ({ projectId, entries, openKey, onOpen, surface = READER_SURFACES.full, focusInstead, above, place, tabs, wide = false }: Readonly<Props>) => {
  const { t } = useTranslation();
  const { dir } = useDirection();
  const [widened, setWidened] = useState(false);
  const index = entries.findIndex((entry) => entry.key === openKey);
  const entry = entries[index];
  const opened = openKey !== null;
  const full = surface === READER_SURFACES.full || widened;
  const previous = entries[index - 1];
  const next = entries[index + 1];
  const close = () => {
    setWidened(false);
    onOpen(null);
  };
  // The reader swaps a dialog for the full view while it stays open, so it returns the focus itself.
  useReturnFocus(opened, focusInstead);
  const escape = useDialogEscape(opened, close);

  // Which side the record now open was reached from, so it slides in from there; none for the first.
  const page = useRef<HTMLDivElement>(null);
  const last = useRef<{ readonly key: string; readonly index: number } | null>(null);
  const [from, setFrom] = useState<"start" | "end" | undefined>(undefined);
  useLayoutEffect(() => {
    const before = last.current;
    last.current = openKey === null || index < 0 ? null : { key: openKey, index };
    if (openKey === null) setFrom(undefined);
    // The open record moves along the list when another one is added before it, and is read on where it was.
    if (last.current === null || before?.key === openKey) return;
    if (before !== null) setFrom(index > before.index ? "end" : "start");
    // Each record is read from its top.
    if (page.current !== null) page.current.scrollTop = 0;
  }, [index, openKey]);

  // What scrolls under the head, such as a list of the record's parts, keeps clear of it however tall its title is.
  const measureHead = useCallback((head: HTMLElement | null) => {
    if (head === null) return undefined;
    const watch = new ResizeObserver(() => { page.current?.style.setProperty("--record-head", `${String(head.offsetHeight)}px`); });
    watch.observe(head);
    return () => { watch.disconnect(); };
  }, []);

  const previousKey = previous?.key;
  const nextKey = next?.key;
  useEffect(() => {
    if (!opened || !full) return undefined;
    const onKey = (event: KeyboardEvent) => {
      if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey || isTyping(event.target)) return;
      // A window over the record, such as a file it links to, keeps its own keys.
      const front = event.target instanceof Element ? event.target.closest('[role="dialog"]') : null;
      if (front !== null && front !== page.current) return;
      // In a right-to-left language the list runs the other way, so the keys follow what the eye sees.
      const back = dir === "rtl" ? "ArrowRight" : "ArrowLeft";
      const forward = dir === "rtl" ? "ArrowLeft" : "ArrowRight";
      const stepTo = (key: string): string | undefined => {
        if (key === back) return previousKey;
        return key === forward ? nextKey : undefined;
      };
      const to = stepTo(event.key);
      if (to === undefined) return;
      event.preventDefault();
      onOpen(to);
    };
    window.addEventListener("keydown", onKey);
    return () => { window.removeEventListener("keydown", onKey); };
  }, [opened, full, dir, previousKey, nextKey, onOpen]);

  const Back = dir === "rtl" ? IconChevronRight : IconChevronLeft;
  const Forward = dir === "rtl" ? IconChevronLeft : IconChevronRight;
  const title = entry?.heading ?? entry?.title ?? "";
  const filePath = entry?.filePath ?? null;
  const heading = (
    // The heading takes the focus a reader opens with, so no button wears a focus ring the person did not tab to.
    <Box component="span" display="block" style={{ overflowWrap: "anywhere", outline: "none" }} tabIndex={-1} data-autofocus data-testid="record-title">
      <InlineText text={title} />
    </Box>
  );
  const actions = (
    <Group gap={4} wrap="nowrap" style={{ flex: "none" }}>
      {filePath !== null && projectId !== null && (
        <Tooltip label={t("record.openFile")}>
          <ActionIcon component="a" href={recordFileUrl(projectId, filePath)} target="_blank" rel="noreferrer" variant="subtle" aria-label={t("record.openFile")}>
            <IconFileText size={18} />
          </ActionIcon>
        </Tooltip>
      )}
      {surface !== READER_SURFACES.full && (
        <Tooltip label={t(full ? "record.leaveFull" : "record.full")}>
          <ActionIcon variant="subtle" aria-label={t(full ? "record.leaveFull" : "record.full")} onClick={() => { setWidened(!full); }}>
            {full ? <IconArrowsMinimize size={18} /> : <IconArrowsMaximize size={18} />}
          </ActionIcon>
        </Tooltip>
      )}
      <Tooltip label={t("actions.close")}>
        <ActionIcon variant="subtle" aria-label={t("actions.close")} onClick={close}>
          <IconX size={18} />
        </ActionIcon>
      </Tooltip>
    </Group>
  );
  const body =
    entry === undefined ? (
      opened && (
        <Text size="sm" c="dimmed" role="status">
          {t("record.gone")}
        </Text>
      )
    ) : (
      <Box key={entry.key} data-testid="record-body">
        {entry.render({ full })}
      </Box>
    );

  if (full) {
    return (
      <Modal.Root opened={opened} onClose={close} fullScreen transitionProps={{ duration: 0 }} returnFocus={false} {...escape}>
        <Modal.Content ref={page} data-testid="record-full">
          <Modal.Header ref={measureHead} className={classes.head}>
            <Group justify="space-between" wrap="nowrap" gap="md" w="100%" align="center">
              <Modal.Title style={{ minWidth: 0 }}>{heading}</Modal.Title>
              <Group gap="xs" wrap="nowrap" style={{ flex: "none" }}>
                <Text size="sm" c="dimmed" style={{ fontVariantNumeric: "tabular-nums", whiteSpace: "nowrap" }} aria-live="polite" data-testid="record-place">
                  {place ?? (index < 0 ? "" : t("record.place", { position: index + 1, total: entries.length }))}
                </Text>
                {actions}
              </Group>
            </Group>
            {tabs}
          </Modal.Header>
          {entries.length > 1 && (
            <>
              <StepButton to={previous} label={t("record.previous")} className={classes.back} onOpen={onOpen}>
                <Back size={28} />
              </StepButton>
              <StepButton to={next} label={t("record.next")} className={classes.forward} onOpen={onOpen}>
                <Forward size={28} />
              </StepButton>
            </>
          )}
          <Modal.Body>
            {above !== undefined && <div className={classes.above}>{above}</div>}
            <div key={openKey} className={classNames(classes.page, classes.slide)} data-from={from} data-wide={wide}>
              {body}
            </div>
          </Modal.Body>
        </Modal.Content>
      </Modal.Root>
    );
  }
  return (
    <Modal.Root opened={opened} onClose={close} size="lg" returnFocus={false} {...escape}>
      <Modal.Overlay />
      <Modal.Content radius="lg" className={classes.window}>
        <Modal.Header>
          <Group justify="space-between" wrap="nowrap" gap="sm" w="100%" align="flex-start">
            <Modal.Title style={{ minWidth: 0 }}>{heading}</Modal.Title>
            {actions}
          </Group>
        </Modal.Header>
        <Modal.Body>{body}</Modal.Body>
      </Modal.Content>
    </Modal.Root>
  );
};

/** The link that shows a record as the file it is, for a record drawn on a page of its own. */
export const OpenFileLink = ({ projectId, path }: Readonly<{ projectId: string; path: string }>) => {
  const { t } = useTranslation();
  return (
    <RecordFileLink projectId={projectId} path={path} size="sm">
      <Group gap={4} wrap="nowrap" component="span">
        <IconFileText size={14} />
        {t("record.openFile")}
      </Group>
    </RecordFileLink>
  );
};
