import type { AssistantPlace } from "@contracts/settings";
import { LAYOUT, NAMESPACES } from "@core/constants";
import { Tooltip, useDirection } from "@mantine/core";
import { IconSparkles, IconX } from "@tabler/icons-react";
import { type PointerEvent, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import classes from "./assistant.module.css";
import { LAUNCHER_SIZE, launcherStyle, placeOf } from "./assistant-place";
import { TOUR_ASSISTANT, TOUR_TARGET_ATTRIBUTE } from "@shared/ui/tour-target";

/** The tooltip goes beside the button, toward the middle of the window, so it never covers the open panel. */
const tooltipSide = (place: AssistantPlace, dir: "ltr" | "rtl"): "left" | "right" => ((place.inline === "end") === (dir === "ltr") ? "left" : "right");

interface Press {
  readonly x: number;
  readonly y: number;
}

/** A button being dragged: where its centre is. */
interface Drag {
  readonly x: number;
  readonly y: number;
}

interface Props {
  readonly place: AssistantPlace;
  readonly opened: boolean;
  /** The panel fills the window, so the button steps aside. */
  readonly hidden: boolean;
  readonly onToggle: () => void;
  readonly onMove: (place: AssistantPlace) => void;
}

/**
 * The assistant's button, floating above everything else. A click opens or closes the assistant; a
 * drag carries the button to any spot in the window, where it stays. Escape drops a drag where it started.
 */
export const AssistantLauncher = ({ place, opened, hidden, onToggle, onMove }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const { dir } = useDirection();
  const press = useRef<Press | null>(null);
  /** Whether the press in hand was a drag, so the one click its release makes does not open the assistant. */
  const dragged = useRef(false);
  const [drag, setDrag] = useState<Drag | null>(null);
  /** The drag as it stands right now; a release can arrive before the last move's render. */
  const live = useRef<Drag | null>(null);
  /** Moves the drag on screen and in `live` together. */
  const trackDrag = (next: Drag | null): void => {
    live.current = next;
    setDrag(next);
  };
  const dragging = drag !== null;

  useEffect(() => {
    if (!dragging) return undefined;
    const onKey = (event: KeyboardEvent): void => {
      if (event.key !== "Escape") return;
      dragged.current = true;
      press.current = null;
      trackDrag(null);
    };
    window.addEventListener("keydown", onKey);
    return () => { window.removeEventListener("keydown", onKey); };
  }, [dragging]);

  const onPointerDown = (event: PointerEvent<HTMLButtonElement>): void => {
    dragged.current = false;
    event.currentTarget.setPointerCapture(event.pointerId);
    press.current = { x: event.clientX, y: event.clientY };
  };
  const onPointerMove = (event: PointerEvent<HTMLButtonElement>): void => {
    const start = press.current;
    if (start === null) return;
    if (live.current === null && Math.hypot(event.clientX - start.x, event.clientY - start.y) < LAYOUT.dragStartPx) return;
    trackDrag({ x: event.clientX, y: event.clientY });
  };
  const onPointerUp = (event: PointerEvent<HTMLButtonElement>): void => {
    const moved = live.current !== null || (press.current !== null && Math.hypot(event.clientX - press.current.x, event.clientY - press.current.y) >= LAYOUT.dragStartPx);
    press.current = null;
    if (!moved) return;
    dragged.current = true;
    trackDrag(null);
    onMove(placeOf(event.clientX, event.clientY, window.innerWidth, window.innerHeight, dir));
  };
  const cancel = (): void => {
    press.current = null;
    trackDrag(null);
  };

  const label = opened ? t("closePanel") : t("openAssistant");
  const half = LAUNCHER_SIZE / 2;
  return (
    <Tooltip label={`${label} · ${t("dragAnywhere")}`} disabled={dragging} position={tooltipSide(place, dir)}>
      <button
        type="button"
        className={classes.launcher}
        data-dragging={dragging}
        aria-label={label}
        aria-expanded={opened}
        data-hidden={hidden}
        {...{ [TOUR_TARGET_ATTRIBUTE]: TOUR_ASSISTANT }}
        style={{ width: LAUNCHER_SIZE, height: LAUNCHER_SIZE, ...(drag === null ? launcherStyle(place) : { left: drag.x - half, top: drag.y - half }) }}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerCancel={cancel}
        onClick={() => {
          if (dragged.current) {
            dragged.current = false;
            return;
          }
          onToggle();
        }}
      >
        {opened ? <IconX size={22} stroke={2} /> : <IconSparkles size={24} stroke={1.8} />}
      </button>
    </Tooltip>
  );
};
