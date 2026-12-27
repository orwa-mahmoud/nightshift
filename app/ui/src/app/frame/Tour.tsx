import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { healthNav } from "@features/health/nav";
import { projectsNav } from "@features/projects/nav";
import { settingsNav } from "@features/settings/nav";
import { Button, Group, Portal, Stack, Text, ThemeIcon, Title, getDefaultZIndex } from "@mantine/core";
import { Dialog } from "@shared/ui/Dialog";
import { useAction } from "@shared/catalog/context";
import { useSettings, useUpdateSettings } from "@shared/settings/use-settings";
import { TOUR_ASSISTANT, TOUR_OPEN, TOUR_TARGET_ATTRIBUTE } from "@shared/ui/tour-target";
import { IconFolderOpen, IconSparkles, type Icon } from "@tabler/icons-react";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import classes from "./tour.module.css";

/** A stop of the tour: its name in the common words, its picture, and the control it points at, if any. */
interface Stop {
  readonly id: "projects" | "project" | "assistant" | "health" | "settings";
  readonly icon: Icon;
  readonly target?: string;
}

/** The tour's stops, in order. A stop that names a target rings that control while it is shown. */
const STOPS: readonly Stop[] = [
  { id: "projects", icon: projectsNav.icon, target: projectsNav.id },
  { id: "project", icon: IconFolderOpen },
  { id: "assistant", icon: IconSparkles, target: TOUR_ASSISTANT },
  { id: "health", icon: healthNav.icon, target: healthNav.id },
  { id: "settings", icon: settingsNav.icon, target: settingsNav.id },
];

/** What a stop's mark shows: the stop being shown, one already seen, or one still ahead. */
const dotState = (index: number, at: number): "current" | "passed" | "ahead" => {
  if (index === at) return "current";
  return index < at ? "passed" : "ahead";
};

/** How far the ring stands off the control it points at. */
const RING_GAP_PX = 6;

/** Where a control is on screen, or null when it is not drawn or is tucked away. */
const placeOfTarget = (target: string): DOMRect | null => {
  const found = document.querySelector<HTMLElement>(`[${TOUR_TARGET_ATTRIBUTE}="${CSS.escape(target)}"]`);
  if (found?.closest('[data-hidden="true"]') !== null) return null;
  const rect = found.getBoundingClientRect();
  return rect.width === 0 || rect.height === 0 ? null : rect;
};

/** True when two places are the same on screen, or both are absent. */
const samePlace = (left: DOMRect | null, right: DOMRect | null): boolean =>
  left === right || (left !== null && right !== null && left.x === right.x && left.y === right.y && left.width === right.width && left.height === right.height);

/** Whether a window other than the tour's own is open, over which the tour would point at what nobody sees. */
const isCovered = (): boolean => [...document.querySelectorAll('[role="dialog"][aria-modal="true"]')].some((dialog) => dialog.querySelector('[data-testid="tour"]') === null);

/** Whether another window is open, followed frame by frame while the tour is offered. */
const useCovered = (offered: boolean): boolean => {
  const [covered, setCovered] = useState(isCovered);
  useEffect(() => {
    if (!offered) return undefined;
    let frame = 0;
    const follow = (): void => {
      setCovered(isCovered());
      frame = requestAnimationFrame(follow);
    };
    follow();
    return () => { cancelAnimationFrame(frame); };
  }, [offered]);
  return covered;
};

/**
 * The place of the control a stop points at, followed frame by frame while the stop is shown, so
 * the ring stays on it while the dock settles, slides or the window changes size.
 */
const useTargetPlace = (target: string | undefined): DOMRect | null => {
  const [place, setPlace] = useState<DOMRect | null>(null);
  useEffect(() => {
    if (target === undefined) {
      setPlace(null);
      return undefined;
    }
    let frame = 0;
    const follow = (): void => {
      const now = placeOfTarget(target);
      setPlace((was) => (samePlace(was, now) ? was : now));
      frame = requestAnimationFrame(follow);
    };
    follow();
    return () => { cancelAnimationFrame(frame); };
  }, [target]);
  return place;
};

/** A ring over the control a stop names, drawn above the tour's backdrop so it stays visible. */
const Spotlight = ({ place }: Readonly<{ place: DOMRect }>) => (
  <Portal>
    <div
      className={classes.spotlight}
      aria-hidden
      data-testid="tour-spotlight"
      style={{
        zIndex: getDefaultZIndex("modal") + 1,
        left: place.left - RING_GAP_PX,
        top: place.top - RING_GAP_PX,
        width: place.width + RING_GAP_PX * 2,
        height: place.height + RING_GAP_PX * 2,
      }}
    />
  </Portal>
);

/**
 * A short walk through the app, offered on the first visit and never again on its own: closing it,
 * at any stop, records that it was seen. It waits while another window is open. Settings opens it again. A core that does not send the
 * setting shows no tour, so an older core never repeats it on every visit.
 */
export const Tour = () => {
  const { t } = useTranslation(NAMESPACES.common);
  const seen = useSettings().data?.settings.tourSeen;
  const update = useUpdateSettings();
  const [at, setAt] = useState(0);
  // Closed is closed, also when that could not be saved; the next visit then offers the tour again.
  const [closed, setClosed] = useState(false);
  const offered = seen === false && !closed;
  const covered = useCovered(offered);
  const opened = offered && !covered;
  const stop = STOPS[at] ?? STOPS[0];
  const last = at === STOPS.length - 1;
  const place = useTargetPlace(opened ? stop?.target : undefined);
  const forward = useRef<HTMLButtonElement>(null);

  const close = (): void => {
    setAt(0);
    setClosed(true);
    update.mutate({ tourSeen: true });
  };

  useAction(
    () => ({
      descriptor: {
        key: TOUR_OPEN,
        kind: ACTION_KINDS.write,
        description: "Open the short tour of the app again, from its first stop. The person closes it when they have seen enough.",
        arguments: { type: "object", properties: {}, required: [], additionalProperties: false },
      },
      run: async () => {
        setAt(0);
        setClosed(false);
        await update.mutateAsync({ tourSeen: false });
      },
    }),
    [],
  );

  if (stop === undefined) return null;
  const StopIcon = stop.icon;
  return (
    <>
      <Dialog
        opened={opened}
        onClose={close}
        title={t("tour.title")}
        centered
        size={440}
        radius="lg"
        padding="xl"
        overlayProps={{ backgroundOpacity: 0.25 }}
        classNames={{ title: classes.eyebrow }}
        closeButtonProps={{ "aria-label": t("tour.close") }}
      >
        <Stack gap="lg" data-testid="tour" data-stop={stop.id}>
          <Stack gap="sm" key={stop.id} className={classes.stop}>
            <ThemeIcon size={52} radius="md" variant="light" aria-hidden>
              <StopIcon size={28} stroke={1.6} />
            </ThemeIcon>
            <Title order={3} className={classes.name}>
              {t(`tour.stops.${stop.id}.name`)}
            </Title>
            <Text c="dimmed" className={classes.body}>
              {t(`tour.stops.${stop.id}.body`)}
            </Text>
          </Stack>
          <Group gap={6} aria-hidden className={classes.dots}>
            {STOPS.map((each, index) => (
              <span key={each.id} className={classes.dot} data-state={dotState(index, at)} />
            ))}
          </Group>
          <Group justify="space-between" gap="xs">
            <Text size="xs" c="dimmed">
              {t("tour.step", { at: at + 1, of: STOPS.length })}
            </Text>
            <Group gap="xs" justify="flex-end" ms="auto">
              {!last && (
                <Button variant="subtle" color="gray" onClick={close}>
                  {t("tour.skip")}
                </Button>
              )}
              {at > 0 && (
                <Button
                  variant="default"
                  onClick={() => {
                    setAt(at - 1);
                    // The first stop has no Back, so the focus moves on to the button that stays.
                    if (at - 1 === 0) forward.current?.focus();
                  }}
                >
                  {t("tour.back")}
                </Button>
              )}
              <Button ref={forward} data-autofocus onClick={() => { if (last) close(); else setAt(at + 1); }}>{last ? t("tour.done") : t("tour.next")}</Button>
            </Group>
          </Group>
        </Stack>
      </Dialog>
      {opened && place !== null && <Spotlight place={place} />}
    </>
  );
};
