import { HTTP_STATUS } from "@contracts/api";
import { NAMESPACES } from "@core/constants";
import { classNames } from "@core/class-names";
import { ActionIcon, Box, Group, Modal, SegmentedControl, Text, Tooltip, useDirection } from "@mantine/core";
import { sessionHeaders, withPass } from "@shared/api/session";
import { DIALOG_LEVEL, useDialogEscape } from "@shared/hooks/use-dialog-escape";
import { useReturnFocus } from "@shared/hooks/use-return-focus";
import { IconAlertTriangle, IconChevronLeft, IconChevronRight, IconFileOff, IconZoomIn, IconZoomOut, IconZoomReset, IconX } from "@tabler/icons-react";
import { type PointerEvent as ReactPointerEvent, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { EvidenceEntry, PairSide } from "./evidence-entries";
import { EVIDENCE_VIEWS, fileOf, nameOf, PAIR_SIDES, shownNameOf } from "./evidence-entries";
import { pinchZoom, pointerDistance, swipeStep, wheelFactor, ZOOM_MIN, ZOOM_STEP, zoomBy } from "./evidence-zoom";
import { receiptImageUrl } from "./paths";
import classes from "./evidence-viewer.module.css";

/** The viewer sits above the receipt reader, so Escape and the arrows reach it first. */
const VIEWER_LEVEL = DIALOG_LEVEL + 1;

const TYPING = new Set(["INPUT", "TEXTAREA", "SELECT", "VIDEO"]);

/**
 * Whether a key press belongs to a field the person is typing in, or to a clip's own controls. The
 * switch of a pair holds none: up and down move it, left and right step on.
 */
const isHeld = (target: EventTarget | null): boolean => {
  if (target instanceof HTMLInputElement && target.type === "radio") return false;
  return target instanceof HTMLElement && (TYPING.has(target.tagName) || target.isContentEditable);
};

/** How a file the viewer asked for stands. */
const FILE_STATES = { loading: "loading", shown: "shown", missing: "missing", failed: "failed" } as const;
type FileState = (typeof FILE_STATES)[keyof typeof FILE_STATES];

/** Why a file did not show: the server has no such file, or it has one that did not arrive. A file that is there stays loading until the picture or the clip draws it. */
const reasonOf = async (src: string): Promise<FileState> => {
  try {
    const response = await fetch(src, { credentials: "same-origin", headers: { ...sessionHeaders(), Range: "bytes=0-0" } });
    if (response.ok) return FILE_STATES.loading;
    return response.status === HTTP_STATUS.notFound ? FILE_STATES.missing : FILE_STATES.failed;
  } catch {
    return FILE_STATES.failed;
  }
};

interface PointerSpot {
  readonly x: number;
  readonly y: number;
}

interface Props {
  readonly projectId: string;
  readonly shiftId: string;
  /** The list the open piece came from, in the order the person steps through it. */
  readonly entries: readonly EvidenceEntry[];
  /** The open piece's place in the list; null when none is open. */
  readonly openIndex: number | null;
  /** Opens another piece of the list, or closes the viewer with null. */
  readonly onOpen: (index: number | null) => void;
  /** Which side of a pair is showing when the viewer opens on that pair. */
  readonly startSide?: PairSide | undefined;
}

const Preview = ({ projectId, shiftId, entry, open, onOpen }: Readonly<{ projectId: string; shiftId: string; entry: EvidenceEntry; open: boolean; onOpen: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const file = fileOf(entry, PAIR_SIDES.before);
  const src = withPass(receiptImageUrl(projectId, shiftId, file.path));
  const name = nameOf(entry, t("receipt.evidence.before"), t("receipt.evidence.after"));
  return (
    <button type="button" className={classes.preview} data-open={open} data-testid="evidence-preview" aria-label={name} aria-current={open ? "true" : undefined} onClick={onOpen}>
      {entry.kind === EVIDENCE_VIEWS.clip ? <video src={src} muted preload="metadata" /> : <img src={src} alt="" loading="lazy" />}
    </button>
  );
};

/**
 * One piece of a shift's evidence, filling the screen. Arrow keys, the buttons at the sides, a swipe
 * and the previews along the bottom move through the list; a picture zooms and pans; a pair switches
 * between before and after in the same place; a clip plays. Escape returns to where the person was.
 */
export const EvidenceViewer = ({ projectId, shiftId, entries, openIndex, onOpen, startSide = PAIR_SIDES.before }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { t: tCommon } = useTranslation();
  const { dir } = useDirection();
  const opened = openIndex !== null;
  const index = openIndex ?? -1;
  const entry = entries[index];
  const previous = index > 0 ? index - 1 : null;
  const next = index >= 0 && index < entries.length - 1 ? index + 1 : null;
  const [side, setSide] = useState<PairSide>(startSide);
  const [zoom, setZoom] = useState(ZOOM_MIN);
  const [pan, setPan] = useState({ x: 0, y: 0 });
  const [panning, setPanning] = useState(false);
  const [fileState, setFileState] = useState<FileState>(FILE_STATES.loading);
  const close = () => { onOpen(null); };
  useReturnFocus(opened);
  const escape = useDialogEscape(opened, close, VIEWER_LEVEL);
  const stage = useRef<HTMLDivElement>(null);
  const film = useRef<HTMLDivElement>(null);
  const pointers = useRef(new Map<number, PointerSpot>());
  const pinch = useRef<{ readonly zoom: number; readonly distance: number } | null>(null);
  const drag = useRef<{ readonly x: number; readonly y: number; readonly panX: number; readonly panY: number } | null>(null);
  const swipeFrom = useRef<number | null>(null);

  const resetView = () => {
    setZoom(ZOOM_MIN);
    setPan({ x: 0, y: 0 });
    setPanning(false);
  };

  useEffect(() => {
    setSide(startSide);
    resetView();
    setFileState(FILE_STATES.loading);
  }, [openIndex, startSide]);

  const file = entry === undefined ? null : fileOf(entry, side);
  const src = file === null ? "" : receiptImageUrl(projectId, shiftId, file.path);
  const shownSrc = src === "" ? "" : withPass(src);

  useEffect(() => { setFileState(FILE_STATES.loading); }, [src]);
  // A picture that fits again stands in the middle again, however it was zoomed out.
  useEffect(() => { if (zoom === ZOOM_MIN) setPan({ x: 0, y: 0 }); }, [zoom]);

  const stepTo = (to: number | null) => {
    if (to === null) return;
    onOpen(to);
  };

  useEffect(() => {
    if (!opened) return undefined;
    const onKey = (event: KeyboardEvent) => {
      if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey || isHeld(event.target)) return;
      const back = dir === "rtl" ? "ArrowRight" : "ArrowLeft";
      const forward = dir === "rtl" ? "ArrowLeft" : "ArrowRight";
      if (event.key !== back && event.key !== forward) return;
      event.preventDefault();
      event.stopPropagation();
      stepTo(event.key === back ? previous : next);
    };
    window.addEventListener("keydown", onKey, { capture: true });
    return () => { window.removeEventListener("keydown", onKey, { capture: true }); };
  }, [opened, dir, previous, next, onOpen]);

  useEffect(() => {
    const node = stage.current;
    if (!opened || node === null) return undefined;
    const onWheel = (event: WheelEvent) => {
      if (entry?.kind === EVIDENCE_VIEWS.clip) return;
      event.preventDefault();
      setZoom((current) => zoomBy(current, wheelFactor(event.deltaY)));
    };
    node.addEventListener("wheel", onWheel, { passive: false });
    return () => { node.removeEventListener("wheel", onWheel); };
  }, [opened, openIndex, entry?.kind]);

  useEffect(() => {
    const open = film.current?.querySelector<HTMLElement>('[data-open="true"]');
    open?.scrollIntoView({ inline: "nearest", block: "nearest" });
  }, [openIndex]);

  const onPointerDown = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (typeof event.currentTarget.setPointerCapture === "function") event.currentTarget.setPointerCapture(event.pointerId);
    pointers.current.set(event.pointerId, { x: event.clientX, y: event.clientY });
    if (pointers.current.size === 2) {
      const [first, second] = [...pointers.current.values()];
      if (first !== undefined && second !== undefined) pinch.current = { zoom, distance: pointerDistance(first.x, first.y, second.x, second.y) };
      drag.current = null;
      swipeFrom.current = null;
      return;
    }
    if (zoom > ZOOM_MIN) {
      drag.current = { x: event.clientX, y: event.clientY, panX: pan.x, panY: pan.y };
      setPanning(true);
      swipeFrom.current = null;
      return;
    }
    swipeFrom.current = event.clientX;
  };

  const onPointerMove = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (!pointers.current.has(event.pointerId)) return;
    pointers.current.set(event.pointerId, { x: event.clientX, y: event.clientY });
    if (pointers.current.size === 2 && pinch.current !== null) {
      const [first, second] = [...pointers.current.values()];
      if (first !== undefined && second !== undefined) setZoom(pinchZoom(pinch.current.zoom, pinch.current.distance, pointerDistance(first.x, first.y, second.x, second.y)));
      return;
    }
    const held = drag.current;
    if (held !== null) setPan({ x: held.panX + (event.clientX - held.x), y: held.panY + (event.clientY - held.y) });
  };

  const onPointerUp = (event: ReactPointerEvent<HTMLDivElement>) => {
    pointers.current.delete(event.pointerId);
    if (pointers.current.size < 2) pinch.current = null;
    if (drag.current !== null) {
      drag.current = null;
      setPanning(false);
    }
    const from = swipeFrom.current;
    swipeFrom.current = null;
    if (from === null || zoom > ZOOM_MIN) return;
    const step = swipeStep(event.clientX - from, dir === "rtl");
    if (step === 1) stepTo(next);
    if (step === -1) stepTo(previous);
  };

  const Back = dir === "rtl" ? IconChevronRight : IconChevronLeft;
  const Forward = dir === "rtl" ? IconChevronLeft : IconChevronRight;
  const beforeWord = t("receipt.evidence.before");
  const afterWord = t("receipt.evidence.after");
  const title = entry === undefined ? t("receipt.evidence.all") : shownNameOf(entry, side, beforeWord, afterWord);
  const zoomed = zoom > ZOOM_MIN;
  const broken = fileState === FILE_STATES.missing || fileState === FILE_STATES.failed;

  const markShown = () => { setFileState(FILE_STATES.shown); };
  const markBroken = () => {
    void reasonOf(src).then((found) => { setFileState(found === FILE_STATES.loading ? FILE_STATES.failed : found); });
  };

  const media = (() => {
    if (entry === undefined || file === null) {
      return opened ? <Text size="sm" role="status">{t("receipt.evidence.empty")}</Text> : null;
    }
    if (broken) {
      return (
        <Group gap="xs" wrap="nowrap" align="flex-start" role="alert" data-testid="evidence-viewer-problem">
          {fileState === FILE_STATES.missing ? <IconFileOff size={18} color="var(--mantine-color-orange-6)" /> : <IconAlertTriangle size={18} color="var(--mantine-color-red-6)" />}
          <Text size="sm">{tCommon(fileState === FILE_STATES.missing ? "record.image.missing" : "record.image.failed")}</Text>
        </Group>
      );
    }
    if (entry.kind === EVIDENCE_VIEWS.clip) {
      return <video key={shownSrc} className={classes.clip} src={shownSrc} controls muted data-testid="evidence-clip" onLoadedData={markShown} onError={markBroken} />;
    }
    return (
      <img
        key={shownSrc}
        className={classes.media}
        src={shownSrc}
        alt={title}
        draggable={false}
        data-testid="evidence-viewer-image"
        style={{ transform: `translate(${String(pan.x)}px, ${String(pan.y)}px) scale(${String(zoom)})` }}
        onLoad={markShown}
        onError={markBroken}
      />
    );
  })();

  return (
    <Modal.Root opened={opened} onClose={close} fullScreen transitionProps={{ duration: 0 }} returnFocus={false} zIndex={VIEWER_LEVEL} {...escape}>
      <Modal.Content data-testid="evidence-viewer" className={classes.frame}>
        <Modal.Header style={{ borderBottom: "1px solid var(--mantine-color-default-border)" }}>
          <Group justify="space-between" wrap="nowrap" gap="md" w="100%" align="center">
            <Box style={{ minWidth: 0 }}>
              <Modal.Title style={{ overflowWrap: "anywhere" }} data-testid="evidence-viewer-title"><bdi>{title}</bdi></Modal.Title>
              {entry !== undefined && (
                <Text size="sm" c="dimmed" data-testid="evidence-viewer-item"><bdi>{entry.item}</bdi></Text>
              )}
            </Box>
            <Group gap="xs" wrap="nowrap" style={{ flex: "none" }}>
              <Text size="sm" c="dimmed" style={{ fontVariantNumeric: "tabular-nums", whiteSpace: "nowrap" }} aria-live="polite" data-testid="evidence-place">
                {index < 0 ? "" : t("receipt.evidence.place", { position: index + 1, total: entries.length })}
              </Text>
              {entry?.kind === EVIDENCE_VIEWS.pair && (
                <SegmentedControl
                  size="xs"
                  value={side}
                  onChange={(value) => { setSide(value === PAIR_SIDES.after ? PAIR_SIDES.after : PAIR_SIDES.before); }}
                  data={[{ value: PAIR_SIDES.before, label: beforeWord }, { value: PAIR_SIDES.after, label: afterWord }]}
                  aria-label={t("receipt.evidence.pair")}
                  data-testid="evidence-pair-switch"
                />
              )}
              {entry?.kind !== EVIDENCE_VIEWS.clip && (
                <>
                  <Tooltip label={t("receipt.evidence.zoomOut")}>
                    <ActionIcon variant="subtle" aria-label={t("receipt.evidence.zoomOut")} disabled={!zoomed} onClick={() => { setZoom((current) => zoomBy(current, 1 / ZOOM_STEP)); }}>
                      <IconZoomOut size={18} />
                    </ActionIcon>
                  </Tooltip>
                  <Tooltip label={t("receipt.evidence.zoomIn")}>
                    <ActionIcon variant="subtle" aria-label={t("receipt.evidence.zoomIn")} onClick={() => { setZoom((current) => zoomBy(current, ZOOM_STEP)); }}>
                      <IconZoomIn size={18} />
                    </ActionIcon>
                  </Tooltip>
                  <Tooltip label={t("receipt.evidence.zoomReset")}>
                    <ActionIcon variant="subtle" aria-label={t("receipt.evidence.zoomReset")} disabled={!zoomed} onClick={resetView}>
                      <IconZoomReset size={18} />
                    </ActionIcon>
                  </Tooltip>
                </>
              )}
              <Tooltip label={tCommon("actions.close")}>
                <ActionIcon variant="subtle" aria-label={tCommon("actions.close")} onClick={close}>
                  <IconX size={18} />
                </ActionIcon>
              </Tooltip>
            </Group>
          </Group>
        </Modal.Header>
        {entries.length > 1 && (
          <>
            <ActionIcon variant="default" className={classNames(classes.step, classes.back)} disabled={previous === null} aria-label={t("receipt.evidence.previous")} onClick={() => { stepTo(previous); }}>
              <Back size={28} />
            </ActionIcon>
            <ActionIcon variant="default" className={classNames(classes.step, classes.forward)} disabled={next === null} aria-label={t("receipt.evidence.next")} onClick={() => { stepTo(next); }}>
              <Forward size={28} />
            </ActionIcon>
          </>
        )}
        <Modal.Body className={classes.body}>
          <div
            ref={stage}
            className={classes.stage}
            data-zoomed={zoomed}
            data-panning={panning}
            data-clip={entry?.kind === EVIDENCE_VIEWS.clip}
            data-testid="evidence-stage"
            onPointerDown={onPointerDown}
            onPointerMove={onPointerMove}
            onPointerUp={onPointerUp}
            onPointerCancel={onPointerUp}
          >
            {media}
          </div>
          {entries.length > 0 && (
            <div ref={film} className={classes.film} data-testid="evidence-film">
              {entries.map((piece, at) => (
                <Preview key={piece.key} projectId={projectId} shiftId={shiftId} entry={piece} open={at === index} onOpen={() => { onOpen(at); }} />
              ))}
            </div>
          )}
        </Modal.Body>
      </Modal.Content>
    </Modal.Root>
  );
};
