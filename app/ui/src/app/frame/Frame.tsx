import type { DockSide, DockVisibility } from "@contracts/settings";
import { BACKGROUND_CHOICES, DEFAULT_ASSISTANT_PLACE, DOCK_SIDES, DOCK_VISIBILITY } from "@contracts/settings";
import { usePhone } from "@shared/hooks/use-phone";
import { clickCall, useCatalog } from "@shared/catalog/context";
import { ProblemReportActions } from "@shared/chat/ProblemReportActions";
import { ProblemReportDialog } from "@shared/chat/ProblemReportDialog";
import { reportError } from "@shared/api/report-error";
import { HistoryRulesActions } from "@shared/settings/HistoryRulesActions";
import { useSettings } from "@shared/settings/use-settings";
import { Suspense, useCallback, useMemo, useState } from "react";
import { Outlet, useLocation, useMatch } from "react-router";
import { ErrorBoundary } from "../errors/ErrorBoundary";
import { PageFailed } from "../errors/PageFailed";
import { NAV_ENTRIES } from "../nav";
import { entryOf } from "@shared/nav";
import { ApprovalNotice } from "../ApprovalNotice";
import { ApprovalPrompt } from "../ApprovalPrompt";
import { FrameActions } from "../FrameActions";
import { useBeside } from "../use-beside";
import { AgentActions } from "@features/agents/AgentActions";
import { ManageAgentActions } from "@features/agents/ManageAgentActions";
import { DecisionActions } from "@features/decisions/DecisionActions";
import { DraftActions } from "@features/drafts/DraftActions";
import { FindingActions } from "@features/findings/FindingActions";
import { ContractActions } from "@features/shifts/contract/ContractActions";
import { ItemActions } from "@features/shifts/ItemActions";
import { ManagePlanActions } from "@features/plans/ManagePlanActions";
import { PlanActions } from "@features/plans/PlanActions";
import { SettingsActions } from "@features/settings/SettingsActions";
import { RepresentativeActions } from "../representative/RepresentativeActions";
import { UpdateActions } from "@shared/updates/UpdateActions";
import { RunningActions } from "@shared/worktrees/RunningActions";
import { GuidedHighlight } from "./GuidedHighlight";
import { type AgentMove, CatalogBridge } from "../CatalogBridge";
import { AgentMark } from "./AgentMark";
import { AssistantLauncher } from "@features/chat/AssistantLauncher";
import { SESSIONS_PAGE_PATHS } from "@features/chat/paths";
import { CONTROL_ROOM_PAGE_PATHS } from "@shared/control-room-paths";
import { ChatPanels } from "@features/chat/ChatPanels";
import { useChatPanel } from "@shared/chat/panel";
import { WebMcpDoor } from "../WebMcpDoor";
import { Background } from "./Background";
import { Dock } from "./Dock";
import { LeaveQuestion } from "./LeaveQuestion";
import { Tour } from "./Tour";
import { UpdatePill } from "./UpdatePill";
import { classNames } from "@core/class-names";
import { useCrowdedName } from "./use-crowded-name";
import classes from "./frame.module.css";
import { PageSkeleton } from "@shared/ui/CardsSkeleton";
import { PageBarProvider, type PageBarSlots, PageMenu, PageMenuProvider, usePageMenuRegistry } from "@shared/ui/PageActions";

/** A page that failed to draw, with a way to draw it again. */
const pageFailed = (retry: () => void) => <PageFailed onRetry={retry} />;

/**
 * Every screen sits in this frame: the background, one card in the top corner with the page's icon,
 * name and tools, the page, and the dock. A page that breaks shows
 * its failure in place; the boundary is keyed by the path, so the dock stays and the next page renders.
 */
export const Frame = () => {
  const location = useLocation();
  const settings = useSettings();
  const catalog = useCatalog();
  const phone = usePhone();
  const dock = settings.data?.settings.dock ?? { side: DOCK_SIDES.left, visibility: DOCK_VISIBILITY.shown };
  const side: DockSide = phone ? DOCK_SIDES.bottom : dock.side;
  const reserved = dock.visibility === DOCK_VISIBILITY.shown;
  // A dock that hides itself lies over the page while it is revealed, and takes no room from it.
  const topDock = side === DOCK_SIDES.top && dock.visibility !== DOCK_VISIBILITY.autoHide ? dock.visibility : undefined;
  const assistantPlace = settings.data?.settings.assistantPlace ?? DEFAULT_ASSISTANT_PLACE;
  const panel = useChatPanel();
  const beside = useBeside();
  // On a conversation's own page the assistant steps aside: the page is the conversation.
  const onSession = useMatch(CONTROL_ROOM_PAGE_PATHS.session) !== null;
  const onConversation = useMatch(SESSIONS_PAGE_PATHS.session) !== null || onSession;
  const [move, setMove] = useState<AgentMove | null>(null);
  /** The bar's places a page fills: its name, its list's tools, its sections and its search; its actions go in the menu. */
  const [title, setTitle] = useState<HTMLElement | null>(null);
  const [tools, setTools] = useState<HTMLElement | null>(null);
  const [sections, setSections] = useState<HTMLElement | null>(null);
  const [search, setSearch] = useState<HTMLElement | null>(null);
  const [primary, setPrimary] = useState<HTMLElement | null>(null);
  const bar: PageBarSlots = useMemo(() => ({ title, tools, sections, search, primary }), [title, tools, sections, search, primary]);
  const crowded = useCrowdedName(title, primary);
  const menu = usePageMenuRegistry();
  const PageIcon = entryOf(NAV_ENTRIES, location.pathname)?.icon;
  const onMoved = useCallback((next: AgentMove) => { setMove(next); }, []);
  const onMoveSeen = useCallback(() => { setMove(null); }, []);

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
      <RepresentativeActions />
      <DecisionActions beside={beside} />
      <PlanActions />
      <ManagePlanActions />
      <ItemActions />
      <ContractActions />
      <AgentActions />
      <ManageAgentActions />
      <DraftActions />
      <FindingActions />
      <ProblemReportActions />
      <SettingsActions />
      <HistoryRulesActions />
      <UpdateActions />
      <RunningActions />
      <GuidedHighlight />
      <CatalogBridge onMoved={onMoved} />
      <WebMcpDoor />
      {/* What opens over the page loads its words by itself, so the page behind never leaves the screen for it. */}
      <Suspense fallback={null}>
        <ApprovalPrompt />
        <ApprovalNotice />
        <ProblemReportDialog />
      </Suspense>
      <Tour />
      <LeaveQuestion />
      <Background choice={settings.data?.settings.background ?? BACKGROUND_CHOICES.shipped} version={settings.dataUpdatedAt} />
      <div className={classes.strip} data-dock={reserved ? side : "none"} data-top-dock={topDock}>
        <div className={classes.stripColumn} data-dock={reserved ? side : "none"}>
          <header className={classes.bar} data-page-bar data-crowded={crowded || undefined}>
            {PageIcon !== undefined && <PageIcon size={18} stroke={1.7} className={classes.pageIcon} aria-hidden />}
            <div ref={setTitle} className={classes.barTitle} />
            <div className={classes.barTools}>
              {/* The sections come first, so switching to one whose list has no tools leaves them in place. */}
              <div ref={setSections} className={classNames(classes.barGroup, classes.barSections)} />
              <div ref={setTools} className={classes.barGroup} />
              <div ref={setSearch} className={classes.barGroup} />
            </div>
            <div className={classes.barActions}>
              {menu.count > 0 && (
                <div className={classes.barGroup}>
                  <PageMenu entries={menu.entries} />
                </div>
              )}
              <div ref={setPrimary} className={classes.barPrimary} />
            </div>
          </header>
          <UpdatePill />
        </div>
      </div>
      <div className={classes.scroller} data-dock={reserved ? side : "none"}>
        <main className={classes.content} data-dock={reserved ? side : "none"}>
          <PageMenuProvider value={menu.registry}>
            <PageBarProvider value={bar}>
              <ErrorBoundary key={location.pathname} where={location.pathname} fallback={pageFailed}>
                <Suspense fallback={<PageSkeleton />}>
                  <Outlet />
                </Suspense>
              </ErrorBoundary>
            </PageBarProvider>
          </PageMenuProvider>
        </main>
      </div>
      {move !== null && <AgentMark move={move} onDone={onMoveSeen} />}
      {/* Until the settings answer, the dock's place is unknown: drawn at once, it would jump and lose a click. */}
      {!settings.isPending && <Dock entries={NAV_ENTRIES} side={dock.side} visibility={dock.visibility} onChange={changeDock} />}
      {/* The panels follow their button, so Tab goes from the button straight into the panel it opened. */}
      <AssistantLauncher
        place={assistantPlace}
        opened={panel.opened}
        hidden={onConversation || (panel.opened && panel.expanded !== null)}
        onToggle={panel.toggle}
        onMove={(place) => { call("assistant.move", { ...place }); }}
      />
      {!onConversation && (
        <ChatPanels button={assistantPlace} places={settings.data?.settings.chatPanels} onPlace={(panel, place) => { call("chat.place", { panel, ...place }); }} />
      )}
    </>
  );
};
