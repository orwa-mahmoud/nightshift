import type { DockSide, DockVisibility } from "@contracts/settings";
import { DOCK_SIDES, DOCK_VISIBILITY } from "@contracts/settings";
import { LAYOUT } from "@core/constants";
import { ActionIcon, Indicator, Tooltip, useDirection } from "@mantine/core";
import { useMediaQuery } from "@mantine/hooks";
import { placeOf, type NavEntry } from "@shared/nav";
import surfaces from "@shared/ui/surfaces.module.css";
import {
  IconChevronDown,
  IconChevronLeft,
  IconChevronRight,
  IconChevronUp,
  IconGripVertical,
} from "@tabler/icons-react";
import { type CSSProperties, type KeyboardEvent, type PointerEvent, type RefObject, useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link, useLocation } from "react-router";
import { TOUR_TARGET_ATTRIBUTE } from "@shared/ui/tour-target";
import classes from "./dock.module.css";
import { classNames } from "@core/class-names";

interface Props {
  readonly entries: readonly NavEntry[];
  readonly side: DockSide;
  readonly visibility: DockVisibility;
  readonly onChange: (change: { side?: DockSide; visibility?: DockVisibility }) => void;
}

const isVertical = (side: DockSide): boolean => side === DOCK_SIDES.left || side === DOCK_SIDES.right;

/** The logical side nearest a point; in right to left, the physical left edge is the dock's right. */
export const nearestSide = (x: number, y: number, width: number, height: number, dir: "ltr" | "rtl"): DockSide => {
  const distances: [DockSide, number][] = [
    [DOCK_SIDES.top, y],
    [DOCK_SIDES.bottom, height - y],
    [dir === "rtl" ? DOCK_SIDES.right : DOCK_SIDES.left, x],
    [dir === "rtl" ? DOCK_SIDES.left : DOCK_SIDES.right, width - x],
  ];
  distances.sort((a, b) => a[1] - b[1]);
  return distances[0]?.[0] ?? DOCK_SIDES.bottom;
};

/** The keys that step along the dock: down and up when it stands, else forward and back in reading order. */
const STEP_KEYS = {
  vertical: { forward: "ArrowDown", backward: "ArrowUp" },
  ltr: { forward: "ArrowRight", backward: "ArrowLeft" },
  rtl: { forward: "ArrowLeft", backward: "ArrowRight" },
} as const;

/** Where a key moves focus among `count` dock items from `index`: a step either way, wrapping, or to either end. */
export const dockKeyTarget = (key: string, index: number, count: number, steps: { readonly forward: string; readonly backward: string }): number | undefined => {
  if (key === steps.forward) return (index + 1) % count;
  if (key === steps.backward) return (index - 1 + count) % count;
  if (key === "Home") return 0;
  return key === "End" ? count - 1 : undefined;
};

/** True when the pointer is within the reveal distance of the dock's edge. */
const nearEdge = (side: DockSide, x: number, y: number, dir: "ltr" | "rtl"): boolean => {
  const edge = LAYOUT.revealEdgePx;
  const physicalLeft = (side === DOCK_SIDES.left) === (dir === "ltr");
  if (side === DOCK_SIDES.top) return y <= edge;
  if (side === DOCK_SIDES.bottom) return y >= window.innerHeight - edge;
  return physicalLeft ? x <= edge : x >= window.innerWidth - edge;
};

/** What `aria-current` says of an entry from where the page stands: its page, a location inside its section, or nothing. */
const ARIA_CURRENT = { page: "page", section: "location" } as const;

const DockItem = ({ entry }: Readonly<{ entry: NavEntry }>) => {
  const { t } = useTranslation();
  const location = useLocation();
  const indicator = entry.useIndicator?.() ?? {};
  const label = t(`nav.${entry.labelKey}`);
  const place = placeOf(entry, location.pathname);
  const Icon = entry.icon;
  return (
    <Tooltip label={label} openDelay={300}>
      <Indicator
        label={indicator.count}
        disabled={indicator.count === undefined || indicator.count === 0}
        size={16}
        offset={4}
      >
        <ActionIcon
          component={Link}
          to={entry.path}
          variant="subtle"
          size="xl"
          radius="md"
          aria-label={label}
          aria-current={place === null ? undefined : ARIA_CURRENT[place]}
          data-active={place !== null}
          data-dock-item
          {...{ [TOUR_TARGET_ATTRIBUTE]: entry.id }}
          className={classes.item}
        >
          <Icon size={20} stroke={1.6} />
          {indicator.running === true && <span className={classes.runningDot} aria-hidden />}
        </ActionIcon>
      </Indicator>
    </Tooltip>
  );
};

/** A dock being dragged: where its corner is, where the grip was taken, and the side it would land on. */
interface Drag {
  readonly left: number;
  readonly top: number;
  readonly grabX: number;
  readonly grabY: number;
  readonly target: DockSide;
}

/** A press on the grip that has not moved far enough to be a drag yet: where it was taken and the dock's corner then. */
interface Press {
  readonly x: number;
  readonly y: number;
  readonly left: number;
  readonly top: number;
}

/** The arrow a collapsed dock shows: it points into the page from the edge the dock is on. */
const OPEN_ARROW = {
  ltr: { [DOCK_SIDES.bottom]: IconChevronUp, [DOCK_SIDES.top]: IconChevronDown, [DOCK_SIDES.left]: IconChevronRight, [DOCK_SIDES.right]: IconChevronLeft },
  rtl: { [DOCK_SIDES.bottom]: IconChevronUp, [DOCK_SIDES.top]: IconChevronDown, [DOCK_SIDES.left]: IconChevronLeft, [DOCK_SIDES.right]: IconChevronRight },
} as const;

/** The arrow on the collapse button: it points toward the edge the dock folds into. */
const COLLAPSE_ARROW = {
  ltr: { [DOCK_SIDES.bottom]: IconChevronDown, [DOCK_SIDES.top]: IconChevronUp, [DOCK_SIDES.left]: IconChevronLeft, [DOCK_SIDES.right]: IconChevronRight },
  rtl: { [DOCK_SIDES.bottom]: IconChevronDown, [DOCK_SIDES.top]: IconChevronUp, [DOCK_SIDES.left]: IconChevronRight, [DOCK_SIDES.right]: IconChevronLeft },
} as const;

/** While dragged, the dock leaves its side and follows the pointer, keeping the spot it was taken by. */
const dragStyle = (drag: Drag): CSSProperties => ({ inset: "auto", left: drag.left, top: drag.top, transform: "none", transition: "none" });

/** True when the pointer has moved from where the grip was pressed far enough to be a drag. */
const pressMoved = (start: Press, event: PointerEvent<HTMLButtonElement>): boolean =>
  Math.hypot(event.clientX - start.x, event.clientY - start.y) >= LAYOUT.dragStartPx;

/** The pointer handlers a grip takes; absent on a phone-sized screen, where the dock does not move. */
interface GripHandlers {
  readonly onPointerDown: (event: PointerEvent<HTMLButtonElement>) => void;
  readonly onPointerMove: (event: PointerEvent<HTMLButtonElement>) => void;
  readonly onPointerUp: (event: PointerEvent<HTMLButtonElement>) => void;
  readonly onPointerCancel: () => void;
}

/**
 * Dragging the dock by its grip: a press becomes a drag once it moves far enough, the dock follows the
 * pointer, and the release lands it on the nearest side. Escape drops a drag where it started.
 * `dragged` says whether the press that just ended moved the dock, so the click it also makes is ignored.
 */
const useDockDrag = (navRef: RefObject<HTMLElement | null>, chosenSide: DockSide, dir: "ltr" | "rtl", onChange: Props["onChange"]) => {
  const [drag, setDrag] = useState<Drag | null>(null);
  const dragging = drag !== null;
  const press = useRef<Press | null>(null);
  const dragged = useRef(false);

  useEffect(() => {
    if (!dragging) return undefined;
    const onKey = (event: globalThis.KeyboardEvent): void => {
      if (event.key !== "Escape") return;
      dragged.current = true;
      press.current = null;
      setDrag(null);
    };
    window.addEventListener("keydown", onKey);
    return () => { window.removeEventListener("keydown", onKey); };
  }, [dragging]);

  const targetOf = (event: PointerEvent<HTMLButtonElement>): DockSide =>
    nearestSide(event.clientX, event.clientY, window.innerWidth, window.innerHeight, dir);
  const grip: GripHandlers = {
    onPointerDown: (event) => {
      dragged.current = false;
      event.currentTarget.setPointerCapture(event.pointerId);
      const box = navRef.current?.getBoundingClientRect();
      press.current = { x: event.clientX, y: event.clientY, left: box?.left ?? event.clientX, top: box?.top ?? event.clientY };
    },
    onPointerMove: (event) => {
      if (drag !== null) {
        setDrag({ ...drag, left: event.clientX - drag.grabX, top: event.clientY - drag.grabY, target: targetOf(event) });
        return;
      }
      const start = press.current;
      if (start === null || !pressMoved(start, event)) return;
      const grabX = start.x - start.left;
      const grabY = start.y - start.top;
      setDrag({ left: event.clientX - grabX, top: event.clientY - grabY, grabX, grabY, target: targetOf(event) });
    },
    onPointerUp: (event) => {
      // A release can arrive before the last move's render, so the press itself also says whether the dock moved.
      const start = press.current;
      const moved = drag !== null || (start !== null && pressMoved(start, event));
      press.current = null;
      if (!moved) return;
      dragged.current = true;
      setDrag(null);
      const next = targetOf(event);
      if (next !== chosenSide) onChange({ side: next });
    },
    onPointerCancel: () => {
      press.current = null;
      setDrag(null);
    },
  };
  return { drag, dragged, grip };
};

/** Whether an auto-hiding dock is revealed: while the pointer is near its edge or over it, or focus is inside it. */
const useReveal = (navRef: RefObject<HTMLElement | null>, visibility: DockVisibility, side: DockSide, dir: "ltr" | "rtl") => {
  const [revealed, setRevealed] = useState(false);
  useEffect(() => {
    if (visibility !== DOCK_VISIBILITY.autoHide) return undefined;
    const onMove = (event: globalThis.PointerEvent): void => {
      const inside = event.target instanceof Node && (navRef.current?.contains(event.target) ?? false);
      setRevealed(inside || nearEdge(side, event.clientX, event.clientY, dir));
    };
    window.addEventListener("pointermove", onMove);
    return () => { window.removeEventListener("pointermove", onMove); };
  }, [navRef, visibility, side, dir]);
  return [revealed, setRevealed] as const;
};

/** Arrow keys step focus along the dock's items, wrapping; Home and End go to either end. */
const useDockKeys = (navRef: RefObject<HTMLElement | null>, vertical: boolean, dir: "ltr" | "rtl") =>
  useCallback(
    (event: KeyboardEvent<HTMLElement>) => {
      const items = [...(navRef.current?.querySelectorAll<HTMLElement>("[data-dock-item]") ?? [])];
      const index = items.indexOf(document.activeElement as HTMLElement);
      if (index === -1) return;
      const next = dockKeyTarget(event.key, index, items.length, STEP_KEYS[vertical ? "vertical" : dir]);
      if (next === undefined) return;
      event.preventDefault();
      items[next]?.focus();
    },
    [navRef, vertical, dir],
  );

/** The outline on the side a dragged dock would land on. */
const Landing = ({ drag }: Readonly<{ drag: Drag }>) => (
  <div
    aria-hidden
    className={classNames(classes.landing, classes[drag.target], isVertical(drag.target) ? classes.landingVertical : classes.landingHorizontal)}
    data-testid="dock-landing"
    data-side={drag.target}
  />
);

interface CollapsedProps {
  readonly navRef: RefObject<HTMLElement | null>;
  readonly side: DockSide;
  readonly dir: "ltr" | "rtl";
  readonly drag: Drag | null;
  /** The grip's handlers, or undefined on a phone-sized screen. */
  readonly grip: GripHandlers | undefined;
  readonly onExpand: () => void;
}

/** A collapsed dock: one button that opens it again, and doubles as its grip. */
const CollapsedDock = ({ navRef, side, dir, drag, grip, onExpand }: Readonly<CollapsedProps>) => {
  const { t } = useTranslation();
  const Arrow = OPEN_ARROW[dir][side];
  return (
    <nav
      key={side}
      ref={navRef}
      style={drag === null ? undefined : dragStyle(drag)}
      aria-label={t("dock.label")}
      className={classNames(classes.dock, classes[side], surfaces.glass, drag === null ? undefined : classes.dragging)}
      data-side={side}
    >
      <Tooltip label={t("dock.expand")}>
        <ActionIcon variant="subtle" size="lg" aria-label={t("dock.expand")} className={grip === undefined ? undefined : classes.grip} {...grip} onClick={onExpand}>
          <Arrow size={18} />
        </ActionIcon>
      </Tooltip>
    </nav>
  );
};

/**
 * The dock: one row or column of entries at the bottom, top, left or right. A person drags it by its
 * grip, and it follows the pointer with an outline on the side it will land on, or picks the side in
 * Settings, and can collapse it or let it hide until the pointer reaches that edge. Escape drops a drag
 * where it started. On a phone-sized screen it stays at the bottom.
 */
export const Dock = ({ entries, side: chosenSide, visibility, onChange }: Readonly<Props>) => {
  const { t } = useTranslation();
  const { dir } = useDirection();
  const phone = useMediaQuery(`(max-width: ${String(LAYOUT.phoneMaxWidth)}px)`);
  const side = phone ? DOCK_SIDES.bottom : chosenSide;
  const vertical = isVertical(side);
  const navRef = useRef<HTMLElement>(null);
  const [revealed, setRevealed] = useReveal(navRef, visibility, side, dir);
  const { drag, dragged, grip } = useDockDrag(navRef, chosenSide, dir, onChange);
  const dragging = drag !== null;
  const onKeyDown = useDockKeys(navRef, vertical, dir);
  const { pathname } = useLocation();
  // On a phone the entries scroll inside the dock, so the open page's own is brought into sight.
  useEffect(() => {
    if (phone) navRef.current?.querySelector("[data-active='true']")?.scrollIntoView({ block: "nearest", inline: "center" });
  }, [phone, pathname]);
  const landing = drag !== null && <Landing drag={drag} />;

  if (visibility === DOCK_VISIBILITY.collapsed) {
    const onExpand = (): void => {
      if (dragged.current) return;
      onChange({ visibility: DOCK_VISIBILITY.shown });
    };
    return (
      <>
        {landing}
        <CollapsedDock navRef={navRef} side={side} dir={dir} drag={drag} grip={phone ? undefined : grip} onExpand={onExpand} />
      </>
    );
  }

  const hidden = visibility === DOCK_VISIBILITY.autoHide && !revealed && !dragging;
  const CollapseArrow = COLLAPSE_ARROW[dir][side];
  return (
    <>
      {landing}
      <nav
        key={side}
        ref={navRef}
        style={drag === null ? undefined : dragStyle(drag)}
        aria-label={t("dock.label")}
        className={classNames(classes.dock, classes[side], surfaces.glass, hidden ? classes.hidden : undefined, dragging ? classes.dragging : undefined)}
        onFocus={() => { setRevealed(true); }}
        onBlur={(event) => {
          if (!event.currentTarget.contains(event.relatedTarget)) setRevealed(false);
        }}
        data-side={side}
        data-hidden={hidden}
      >
        <div role="toolbar" aria-orientation={vertical ? "vertical" : "horizontal"} className={classNames(classes.toolbar, vertical ? classes.vertical : classes.horizontal)} onKeyDown={onKeyDown}>
          {!phone && (
            <Tooltip label={t("dock.grip")}>
              {/* A key press moves nothing, so Tab passes it: Settings has the side to pick. */}
              <ActionIcon variant="transparent" size="md" tabIndex={-1} aria-label={t("dock.grip")} className={classes.grip} {...grip}>
                <IconGripVertical size={16} style={vertical ? undefined : { transform: "rotate(90deg)" }} />
              </ActionIcon>
            </Tooltip>
          )}
          {entries.map((entry) => (
            <DockItem key={entry.id} entry={entry} />
          ))}
          <Tooltip label={t("dock.collapse")}>
            <ActionIcon
              variant="subtle"
              size="xl"
              radius="md"
              aria-label={t("dock.collapse")}
              data-dock-item
              onClick={() => { onChange({ visibility: DOCK_VISIBILITY.collapsed }); }}
            >
              <CollapseArrow size={20} />
            </ActionIcon>
          </Tooltip>
        </div>
      </nav>
    </>
  );
};
