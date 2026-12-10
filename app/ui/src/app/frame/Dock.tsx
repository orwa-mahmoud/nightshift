import type { DockSide, DockVisibility } from "@contracts/settings";
import { DOCK_SIDES, DOCK_VISIBILITY } from "@contracts/settings";
import { LAYOUT } from "@core/constants";
import { ActionIcon, Indicator, Menu, Tooltip, useDirection } from "@mantine/core";
import { useMediaQuery } from "@mantine/hooks";
import type { NavEntry } from "@shared/nav";
import surfaces from "@shared/ui/surfaces.module.css";
import {
  IconChevronUp,
  IconDots,
  IconEye,
  IconEyeOff,
  IconGripVertical,
  IconLayoutBottombarCollapse,
} from "@tabler/icons-react";
import { type CSSProperties, type KeyboardEvent, type PointerEvent, type ReactNode, useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link, matchPath, useLocation } from "react-router";
import classes from "./dock.module.css";
import { classNames } from "@core/class-names";

interface Props {
  readonly entries: readonly NavEntry[];
  readonly side: DockSide;
  readonly visibility: DockVisibility;
  readonly onChange: (change: { side?: DockSide; visibility?: DockVisibility }) => void;
  /** Buttons the frame adds after the pages, such as the assistant. */
  readonly extra?: ReactNode;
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

/** True when the pointer is within the reveal distance of the dock's edge. */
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

const nearEdge = (side: DockSide, x: number, y: number, dir: "ltr" | "rtl"): boolean => {
  const edge = LAYOUT.revealEdgePx;
  const physicalLeft = (side === DOCK_SIDES.left) === (dir === "ltr");
  if (side === DOCK_SIDES.top) return y <= edge;
  if (side === DOCK_SIDES.bottom) return y >= window.innerHeight - edge;
  return physicalLeft ? x <= edge : x >= window.innerWidth - edge;
};

const DockItem = ({ entry }: Readonly<{ entry: NavEntry }>) => {
  const { t } = useTranslation();
  const location = useLocation();
  const indicator = entry.useIndicator?.() ?? {};
  const label = t(`nav.${entry.labelKey}`);
  const currentPage = matchPath(entry.path, location.pathname) !== null;
  const sectionPath = entry.sectionPath ?? (entry.path === "/" ? undefined : entry.path);
  const currentSection = sectionPath !== undefined && matchPath({ path: sectionPath, end: false }, location.pathname) !== null;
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
          aria-current={currentPage ? "page" : currentSection ? "location" : undefined}
          data-active={currentPage || currentSection}
          data-dock-item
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

/** While dragged, the dock leaves its side and follows the pointer, keeping the spot it was taken by. */
const dragStyle = (drag: Drag): CSSProperties => ({ inset: "auto", left: drag.left, top: drag.top, transform: "none", transition: "none" });

/**
 * The dock: one row or column of entries at the bottom, top, left or right. A person drags it by its
 * grip, and it follows the pointer with an outline on the side it will land on, or picks the side from
 * its menu, and can collapse it or let it hide until the pointer reaches that edge. Escape drops a drag
 * where it started. On a phone-sized screen it stays at the bottom.
 */
export const Dock = ({ entries, side: chosenSide, visibility, onChange, extra }: Readonly<Props>) => {
  const { t } = useTranslation();
  const { dir } = useDirection();
  const phone = useMediaQuery(`(max-width: ${String(LAYOUT.phoneMaxWidth)}px)`);
  const side = phone ? DOCK_SIDES.bottom : chosenSide;
  const vertical = isVertical(side);
  const [revealed, setRevealed] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);
  const [drag, setDrag] = useState<Drag | null>(null);
  const dragging = drag !== null;
  const navRef = useRef<HTMLElement>(null);

  useEffect(() => {
    if (visibility !== DOCK_VISIBILITY.autoHide) return undefined;
    const onMove = (event: globalThis.PointerEvent): void => {
      const inside = event.target instanceof Node && (navRef.current?.contains(event.target) ?? false);
      setRevealed(inside || nearEdge(side, event.clientX, event.clientY, dir));
    };
    window.addEventListener("pointermove", onMove);
    return () => { window.removeEventListener("pointermove", onMove); };
  }, [visibility, side, dir]);

  const onKeyDown = useCallback(
    (event: KeyboardEvent<HTMLElement>) => {
      const items = [...(navRef.current?.querySelectorAll<HTMLElement>("[data-dock-item]") ?? [])];
      const index = items.indexOf(document.activeElement as HTMLElement);
      if (index === -1) return;
      const next = dockKeyTarget(event.key, index, items.length, STEP_KEYS[vertical ? "vertical" : dir]);
      if (next === undefined) return;
      event.preventDefault();
      items[next]?.focus();
    },
    [vertical, dir],
  );

  useEffect(() => {
    if (!dragging) return undefined;
    const onKey = (event: globalThis.KeyboardEvent): void => {
      if (event.key === "Escape") setDrag(null);
    };
    window.addEventListener("keydown", onKey);
    return () => { window.removeEventListener("keydown", onKey); };
  }, [dragging]);

  const targetOf = (event: PointerEvent<HTMLButtonElement>): DockSide =>
    nearestSide(event.clientX, event.clientY, window.innerWidth, window.innerHeight, dir);
  const onGripDown = (event: PointerEvent<HTMLButtonElement>): void => {
    event.currentTarget.setPointerCapture(event.pointerId);
    const box = navRef.current?.getBoundingClientRect();
    const left = box?.left ?? event.clientX;
    const top = box?.top ?? event.clientY;
    setDrag({ left, top, grabX: event.clientX - left, grabY: event.clientY - top, target: side });
  };
  const onGripMove = (event: PointerEvent<HTMLButtonElement>): void => {
    if (drag === null) return;
    setDrag({ ...drag, left: event.clientX - drag.grabX, top: event.clientY - drag.grabY, target: targetOf(event) });
  };
  const onGripUp = (event: PointerEvent<HTMLButtonElement>): void => {
    if (drag === null) return;
    setDrag(null);
    const next = targetOf(event);
    if (next !== chosenSide) onChange({ side: next });
  };

  if (visibility === DOCK_VISIBILITY.collapsed) {
    return (
      <nav aria-label={t("dock.label")} className={classNames(classes.dock, classes[side], surfaces.glass)}>
        <Tooltip label={t("dock.expand")}>
          <ActionIcon variant="subtle" size="lg" aria-label={t("dock.expand")} onClick={() => { onChange({ visibility: DOCK_VISIBILITY.shown }); }}>
            <IconChevronUp size={18} />
          </ActionIcon>
        </Tooltip>
      </nav>
    );
  }

  const hidden = visibility === DOCK_VISIBILITY.autoHide && !revealed && !menuOpen && !dragging;
  return (
    <>
      {drag !== null && (
        <div
          aria-hidden
          className={classNames(classes.landing, classes[drag.target], isVertical(drag.target) ? classes.landingVertical : classes.landingHorizontal)}
          data-testid="dock-landing"
          data-side={drag.target}
        />
      )}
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
              <ActionIcon
                variant="transparent"
                size="md"
                aria-label={t("dock.grip")}
                className={classes.grip}
                onPointerDown={onGripDown}
                onPointerMove={onGripMove}
                onPointerUp={onGripUp}
                onPointerCancel={() => { setDrag(null); }}
              >
                <IconGripVertical size={16} style={vertical ? undefined : { transform: "rotate(90deg)" }} />
              </ActionIcon>
            </Tooltip>
          )}
          {entries.map((entry) => (
            <DockItem key={entry.id} entry={entry} />
          ))}
          {extra}
          <Menu position={vertical ? "right" : "top"} withinPortal onChange={setMenuOpen} transitionProps={{ duration: 160, transition: "pop" }}>
            <Menu.Target>
              <ActionIcon variant="subtle" size="xl" radius="md" aria-label={t("dock.menu")} data-dock-item>
                <IconDots size={20} />
              </ActionIcon>
            </Menu.Target>
            <Menu.Dropdown>
              {!phone &&
                Object.values(DOCK_SIDES).map((value) => (
                  <Menu.Item key={value} onClick={() => { onChange({ side: value }); }} disabled={value === side}>
                    {t(`dock.sides.${value}`)}
                  </Menu.Item>
                ))}
              <Menu.Divider />
              {visibility !== DOCK_VISIBILITY.shown && (
                <Menu.Item leftSection={<IconEye size={14} />} onClick={() => { onChange({ visibility: DOCK_VISIBILITY.shown }); }}>
                  {t("dock.show")}
                </Menu.Item>
              )}
              <Menu.Item leftSection={<IconLayoutBottombarCollapse size={14} />} onClick={() => { onChange({ visibility: DOCK_VISIBILITY.collapsed }); }}>
                {t("dock.collapse")}
              </Menu.Item>
              {visibility !== DOCK_VISIBILITY.autoHide && (
                <Menu.Item leftSection={<IconEyeOff size={14} />} onClick={() => { onChange({ visibility: DOCK_VISIBILITY.autoHide }); }}>
                  {t("dock.autoHide")}
                </Menu.Item>
              )}
            </Menu.Dropdown>
          </Menu>
        </div>
      </nav>
    </>
  );
};
