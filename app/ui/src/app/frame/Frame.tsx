import type { DockSide, DockVisibility } from "@contracts/settings";
import { BACKGROUND_CHOICES, DOCK_SIDES, DOCK_VISIBILITY } from "@contracts/settings";
import { LAYOUT } from "@core/constants";
import { ActionIcon, Tooltip } from "@mantine/core";
import { useMediaQuery } from "@mantine/hooks";
import { useSettings, useUpdateSettings } from "@shared/settings/use-settings";
import surfaces from "@shared/ui/surfaces.module.css";
import { IconX } from "@tabler/icons-react";
import { Suspense } from "react";
import { useTranslation } from "react-i18next";
import { Outlet, useLocation } from "react-router";
import { ErrorBoundary } from "../errors/ErrorBoundary";
import { PageFailed } from "../errors/PageFailed";
import { NAV_ENTRIES } from "../nav";
import { Background } from "./Background";
import { Dock } from "./Dock";
import { useFocusMode } from "./focus-mode";
import classes from "./frame.module.css";
import { StateView } from "@shared/ui/StateView";

/**
 * Every screen sits in this frame: the background, the page, and the dock. A page that breaks shows
 * its failure in place; the boundary is keyed by the path, so the dock stays and the next page renders.
 */
export const Frame = () => {
  const { t } = useTranslation();
  const location = useLocation();
  const focus = useFocusMode();
  const settings = useSettings();
  const update = useUpdateSettings();
  const phone = useMediaQuery(`(max-width: ${LAYOUT.phoneMaxWidth}px)`) ?? false;
  const dock = settings.data?.settings.dock ?? { side: DOCK_SIDES.bottom, visibility: DOCK_VISIBILITY.shown };
  const side: DockSide = phone ? DOCK_SIDES.bottom : dock.side;
  const reserved = !focus.active && dock.visibility === DOCK_VISIBILITY.shown;

  const changeDock = (change: { side?: DockSide; visibility?: DockVisibility }): void => {
    update.mutate({ dock: change });
  };

  return (
    <>
      <Background choice={settings.data?.settings.background ?? BACKGROUND_CHOICES.shipped} version={settings.dataUpdatedAt} />
      <main className={classes.content} data-dock={reserved ? side : "none"}>
        <ErrorBoundary key={location.pathname} where={location.pathname} fallback={(retry) => <PageFailed onRetry={retry} />}>
          <Suspense fallback={<StateView state={{ kind: "loading" }} />}>
            <Outlet />
          </Suspense>
        </ErrorBoundary>
      </main>
      {focus.active ? (
        <Tooltip label={t("focus.exit")}>
          <ActionIcon
            className={`${classes.focusClose} ${surfaces.glass}`}
            variant="subtle"
            size="lg"
            radius="xl"
            aria-label={t("focus.exit")}
            onClick={focus.exit}
          >
            <IconX size={18} />
          </ActionIcon>
        </Tooltip>
      ) : (
        <Dock entries={NAV_ENTRIES} side={dock.side} visibility={dock.visibility} onChange={changeDock} onFocusMode={focus.enter} />
      )}
    </>
  );
};
