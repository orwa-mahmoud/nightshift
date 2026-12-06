import type { DockSide, DockVisibility } from "@contracts/settings";
import { BACKGROUND_CHOICES, DOCK_SIDES, DOCK_VISIBILITY } from "@contracts/settings";
import { LAYOUT, NAMESPACES } from "@core/constants";
import { ActionIcon, Tooltip } from "@mantine/core";
import { useMediaQuery } from "@mantine/hooks";
import { clickCall, useCatalog } from "@shared/catalog/context";
import { reportError } from "@shared/api/report-error";
import { useSettings } from "@shared/settings/use-settings";
import { IconMessageCircle } from "@tabler/icons-react";
import { Suspense, useCallback, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Outlet, useLocation } from "react-router";
import { ErrorBoundary } from "../errors/ErrorBoundary";
import { PageFailed } from "../errors/PageFailed";
import { NAV_ENTRIES } from "../nav";
import { ApprovalPrompt } from "../ApprovalPrompt";
import { FrameActions } from "../FrameActions";
import { type AgentMove, CatalogBridge } from "../CatalogBridge";
import { AgentMark } from "./AgentMark";
import { ChatPanel } from "@features/chat/chat-panel";
import { useChatPanel } from "@shared/chat/panel";
import { WebMcpDoor } from "../WebMcpDoor";
import { Background } from "./Background";
import { Dock } from "./Dock";
import classes from "./frame.module.css";
import { StateView } from "@shared/ui/StateView";
import { PageBarProvider, type PageBarSlots, PageMenu, PageMenuProvider, usePageMenuRegistry } from "@shared/ui/PageActions";

/** A page that failed to draw, with a way to draw it again. */
const pageFailed = (retry: () => void) => <PageFailed onRetry={retry} />;

/**
 * Every screen sits in this frame: the background, the bar across the top that each page fills, the page, and the dock. A page that breaks shows
 * its failure in place; the boundary is keyed by the path, so the dock stays and the next page renders.
 */
export const Frame = () => {
  const { t: tChat } = useTranslation(NAMESPACES.chat);
  const location = useLocation();
  const settings = useSettings();
  const catalog = useCatalog();
  const phone = useMediaQuery(`(max-width: ${String(LAYOUT.phoneMaxWidth)}px)`);
  const dock = settings.data?.settings.dock ?? { side: DOCK_SIDES.bottom, visibility: DOCK_VISIBILITY.shown };
  const side: DockSide = phone ? DOCK_SIDES.bottom : dock.side;
  const reserved = dock.visibility === DOCK_VISIBILITY.shown;
  const panel = useChatPanel();
  const [move, setMove] = useState<AgentMove | null>(null);
  /** The bar's places a page fills: its name, its list's tools, its sections and its search; its actions go in the menu. */
  const [title, setTitle] = useState<HTMLElement | null>(null);
  const [tools, setTools] = useState<HTMLElement | null>(null);
  const [sections, setSections] = useState<HTMLElement | null>(null);
  const [search, setSearch] = useState<HTMLElement | null>(null);
  const bar: PageBarSlots = useMemo(() => ({ title, tools, sections, search }), [title, tools, sections, search]);
  const menu = usePageMenuRegistry();
  const onMoved = useCallback((next: AgentMove) => { setMove(next); }, []);

  /** The dock's and the close button's clicks go through the catalog, like an agent's calls. */
  const call = (key: string, args: Record<string, unknown> = {}): void => {
    catalog.execute(clickCall(key, args)).catch((error: unknown) => { reportError(error, key); });
  };
  const changeDock = (change: { side?: DockSide; visibility?: DockVisibility }): void => {
    if (change.side !== undefined) call("dock.move", { side: change.side });
    if (change.visibility !== undefined) call("dock.visibility", { visibility: change.visibility });
  };

  return (
    <>
      <FrameActions />
      <CatalogBridge onMoved={onMoved} />
      <WebMcpDoor />
      <ApprovalPrompt />
      <Background choice={settings.data?.settings.background ?? BACKGROUND_CHOICES.shipped} version={settings.dataUpdatedAt} />
      <main className={classes.content} data-dock={reserved ? side : "none"}>
        <header className={classes.bar} data-page-bar>
          <div ref={setTitle} className={classes.barTitle} />
          <div className={classes.barEnd}>
            <div ref={setTools} className={classes.barGroup} />
            <div ref={setSections} className={classes.barGroup} />
            {menu.count > 0 && (
              <div className={classes.barGroup}>
                <PageMenu entries={menu.entries} />
              </div>
            )}
            <div ref={setSearch} className={classes.barGroup} />
          </div>
        </header>
        <PageMenuProvider value={menu.registry}>
        <PageBarProvider value={bar}>
          <ErrorBoundary key={location.pathname} where={location.pathname} fallback={pageFailed}>
            <Suspense fallback={<StateView state={{ kind: "loading" }} />}>
              <Outlet />
            </Suspense>
          </ErrorBoundary>
        </PageBarProvider>
        </PageMenuProvider>
      </main>
      <ChatPanel />
      {move !== null && <AgentMark move={move} onDone={() => { setMove(null); }} />}
      <Dock
        entries={NAV_ENTRIES}
        side={dock.side}
        visibility={dock.visibility}
        onChange={changeDock}
        extra={
          <Tooltip label={tChat("openAssistant")}>
            <ActionIcon variant={panel.opened ? "light" : "subtle"} size="xl" radius="md" aria-label={tChat("openAssistant")} aria-pressed={panel.opened} onClick={panel.toggle} data-dock-item>
              <IconMessageCircle size={20} />
            </ActionIcon>
          </Tooltip>
        }
      />
    </>
  );
};
