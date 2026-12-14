import { ActionIcon, Anchor, Box, Drawer, Group, Modal, Text, Title, Tooltip, useDirection } from "@mantine/core";
import { IconArrowsMaximize, IconArrowsMinimize, IconChevronLeft, IconChevronRight, IconFileText, IconX } from "@tabler/icons-react";
import { type ReactNode, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { useReturnFocus } from "@shared/hooks/use-return-focus";
import { recordFileUrl } from "./paths";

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

/** How a record first opens: beside the page, as a dialog over it (a short record), or filling the screen. */
export const READER_SURFACES = { drawer: "drawer", dialog: "dialog", full: "full" } as const;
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
}

const TYPING = new Set(["INPUT", "TEXTAREA", "SELECT"]);

/** Whether a key press belongs to a field the person is typing in. */
const isTyping = (target: EventTarget | null): boolean => target instanceof HTMLElement && (TYPING.has(target.tagName) || target.isContentEditable);

/**
 * One record, open beside the page it came from, as a dialog, or filling the screen. In full view
 * the arrows and the left and right keys move through the list the record came from, the place
 * reads "3 of 12", and Escape returns to the page. "Open the file" is one click away in every view.
 */
export const RecordReader = ({ projectId, entries, openKey, onOpen, surface = READER_SURFACES.drawer }: Readonly<Props>) => {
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
  // The reader swaps a drawer or a dialog for the full view while it stays open, so it returns the focus itself.
  useReturnFocus(opened);

  const previousKey = previous?.key;
  const nextKey = next?.key;
  useEffect(() => {
    if (!opened || !full) return undefined;
    const onKey = (event: KeyboardEvent) => {
      if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey || isTyping(event.target)) return;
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
    <Title order={2} size="h4" style={{ overflowWrap: "anywhere", outline: "none" }} tabIndex={-1} data-autofocus data-testid="record-title">
      {title}
    </Title>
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
      <Modal.Root opened={opened} onClose={close} fullScreen transitionProps={{ duration: 0 }} returnFocus={false}>
        <Modal.Content data-testid="record-full">
          <Modal.Header style={{ borderBottom: "1px solid var(--mantine-color-default-border)" }}>
            <Group justify="space-between" wrap="nowrap" gap="md" w="100%" align="center">
              <Modal.Title style={{ minWidth: 0 }}>{heading}</Modal.Title>
              <Group gap="xs" wrap="nowrap" style={{ flex: "none" }}>
                <ActionIcon variant="default" disabled={previous === undefined} aria-label={t("record.previous")} onClick={() => { if (previous !== undefined) onOpen(previous.key); }}>
                  <Back size={18} />
                </ActionIcon>
                <Text size="sm" style={{ fontVariantNumeric: "tabular-nums", whiteSpace: "nowrap" }} aria-live="polite" data-testid="record-place">
                  {index < 0 ? "" : t("record.place", { position: index + 1, total: entries.length })}
                </Text>
                <ActionIcon variant="default" disabled={next === undefined} aria-label={t("record.next")} onClick={() => { if (next !== undefined) onOpen(next.key); }}>
                  <Forward size={18} />
                </ActionIcon>
                {actions}
              </Group>
            </Group>
          </Modal.Header>
          <Modal.Body>
            <Box p="lg" maw={1100} mx="auto">
              {body}
            </Box>
          </Modal.Body>
        </Modal.Content>
      </Modal.Root>
    );
  }
  if (surface === READER_SURFACES.dialog) {
    return (
      <Modal.Root opened={opened} onClose={close} size="lg" returnFocus={false}>
        <Modal.Overlay />
        <Modal.Content radius="lg">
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
  }
  return (
    <Drawer.Root opened={opened} onClose={close} position="right" size="xl" returnFocus={false}>
      <Drawer.Overlay />
      <Drawer.Content>
        <Drawer.Header>
          <Group justify="space-between" wrap="nowrap" gap="sm" w="100%" align="flex-start">
            <Drawer.Title style={{ minWidth: 0 }}>{heading}</Drawer.Title>
            {actions}
          </Group>
        </Drawer.Header>
        <Drawer.Body>{body}</Drawer.Body>
      </Drawer.Content>
    </Drawer.Root>
  );
};

/** The link that shows a record as the file it is, for a record drawn on a page of its own. */
export const OpenFileLink = ({ projectId, path }: Readonly<{ projectId: string; path: string }>) => {
  const { t } = useTranslation();
  return (
    <Anchor href={recordFileUrl(projectId, path)} target="_blank" rel="noreferrer" size="sm">
      <Group gap={4} wrap="nowrap" component="span">
        <IconFileText size={14} />
        {t("record.openFile")}
      </Group>
    </Anchor>
  );
};
