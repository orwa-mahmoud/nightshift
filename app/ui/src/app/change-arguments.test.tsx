import type { ActionDescriptor, ActionKind } from "@contracts/catalog";
import { ACTION_KINDS, APPROVAL_POLICIES } from "@contracts/catalog";
import type { ChatSessionSummary } from "@contracts/chat";
import { i18n } from "@core/i18n";
import { AgentActions } from "@features/agents/AgentActions";
import { AgentsPage } from "@features/agents/AgentsPage";
import { ManageAgentActions } from "@features/agents/ManageAgentActions";
import { useAttestationActions } from "@features/attestation/use-attestation-actions";
import { CharactersPage } from "@features/characters/CharactersPage";
import { useSkillActions } from "@features/characters/use-skill-actions";
import { ChatView } from "@features/chat/ChatView";
import { SessionCharacter } from "@features/chat/SessionCharacter";
import { SessionsPage } from "@features/chat/SessionsPage";
import { SkillsMenu } from "@features/chat/SkillsMenu";
import { BulkAnswerActions } from "@features/decisions/BulkAnswer";
import { DecisionActions } from "@features/decisions/DecisionActions";
import { WalkActions } from "@features/decisions/WalkActions";
import { DelegationsPage } from "@features/delegations/DelegationsPage";
import { DraftActions } from "@features/drafts/DraftActions";
import { IssueActions } from "@features/drafts/IssueActions";
import { FindingActions } from "@features/findings/FindingActions";
import { Maintenance } from "@features/health/Maintenance";
import { Retention } from "@features/health/Retention";
import { ShiftFolders } from "@features/health/Storage";
import { SupportFile } from "@features/health/SupportFile";
import { RoomPanel } from "@features/sharing/Room";
import { Sharing } from "@features/sharing/Sharing";
import { HistoryCleanup } from "@features/history/HistoryCleanup";
import { useBoardChange } from "@features/plans/board/use-board";
import { useBoardActions } from "@features/plans/board/use-board-actions";
import { CouncilPage } from "@features/plans/council/CouncilPage";
import { CouncilsSection } from "@features/plans/council/CouncilsSection";
import { ContentActions } from "@features/plans/actions/ContentActions";
import { SuggestionActions } from "@features/plans/actions/SuggestionActions";
import { TeamActions } from "@features/plans/actions/TeamActions";
import { ManagePlanActions } from "@features/plans/ManagePlanActions";
import { PlanPage } from "@features/plans/PlanPage";
import { ProjectsPage } from "@features/projects/ProjectsPage";
import { SchedulesPage } from "@features/schedules/SchedulesPage";
import { SettingsActions } from "@features/settings/SettingsActions";
import { AcceptItems } from "@features/shifts/AcceptItems";
import { ArchiveShift } from "@features/shifts/ArchiveShift";
import { NOBODY } from "@features/shifts/at-work";
import { AskToDelete } from "@features/shifts/DeleteShift";
import { ContractActions } from "@features/shifts/contract/ContractActions";
import { ItemActions } from "@features/shifts/ItemActions";
import { useItemMarks } from "@features/shifts/ItemMark";
import { PausedShift } from "@features/shifts/PausedShift";
import { ShiftActions } from "@features/shifts/shift-panels";
import { ShiftsPanel } from "@features/shifts/ShiftsPanel";
import { StoppingShift } from "@features/shifts/StoppingShift";
import { WaitingChanges } from "@features/shifts/WaitingChanges";
import { LEFT_OUT, useArgumentWords } from "@shared/approval/argument-words";
import { ActionCatalog, type ActionDefinition } from "@shared/catalog/catalog";
import { useCatalogActions } from "@shared/catalogs/use-catalog-actions";
import { MigrateRecords } from "@shared/projects/MigrateRecords";
import { RecordsFolder } from "@shared/projects/RecordsFolder";
import { DELETE_KINDS, DeleteFiled } from "@shared/history/DeleteFiled";
import { HistoryRulesActions } from "@shared/settings/HistoryRulesActions";
import { ResetShift } from "@shared/shifts/ResetShift";
import { Unwatched } from "@shared/shifts/Unwatched";
import { UpdateActions } from "@shared/updates/UpdateActions";
import { ControlRoomActions } from "@features/control-room/ControlRoomActions";
import { useTakingOut } from "@features/control-room/storage/TakingOut";
import { RunningActions } from "@shared/worktrees/RunningActions";
import { useRemoveWorktree } from "@shared/worktrees/use-remove-worktree";
import { waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../test/fetch-stub";
import { renderWithProviders } from "../../test/render";
import { emptyShift } from "../../test/shift";
import { Tour } from "./frame/Tour";
import { usePersonActions } from "./person-actions";
import { RepresentativeActions } from "./representative/RepresentativeActions";

const NIGHT = emptyShift("night");
const SESSION: ChatSessionSummary = {
  id: "s1",
  host: "claude",
  connection: null,
  model: null,
  effort: null,
  purpose: "assistant",
  projectId: null,
  shiftId: null,
  title: "Hello",
  state: "idle",
  createdAt: "2026-12-06T05:00:00Z",
  character: { character: null, from: null },
  skills: [],
  askBefore: APPROVAL_POLICIES.writes,
};
const asItIs = (path: string): string => path;

/** Offers what a hook does, for a page that calls it only once its records are read. */
const Offers = ({ useChanges }: Readonly<{ useChanges: () => void }>) => {
  useChanges();
  return null;
};

/** Every file that offers a change to an agent, by its path, with the part of the app that puts it there. */
const PARTS: Readonly<Record<string, ReactNode>> = {
  "app/representative/use-conversations.ts": <RepresentativeActions />,
  "app/representative/use-councils.ts": <RepresentativeActions />,
  "app/representative/use-shift-work.ts": <RepresentativeActions />,
  "app/frame/Tour.tsx": <Tour />,
  "app/person-actions.ts": <Offers useChanges={usePersonActions} />,
  "features/agents/AgentActions.tsx": <AgentActions />,
  "features/agents/AgentsPage.tsx": <AgentsPage />,
  "features/agents/ManageAgentActions.tsx": <ManageAgentActions />,
  "features/attestation/use-attestation-actions.ts": <Offers useChanges={() => { useAttestationActions("p1", undefined, undefined, undefined); }} />,
  "features/characters/use-character-actions.ts": <CharactersPage />,
  "features/characters/use-skill-actions.ts": <Offers useChanges={() => { useSkillActions(undefined); }} />,
  "features/chat/SessionCharacter.tsx": <SessionCharacter session={SESSION} onSeat={() => undefined} onProblem={() => undefined} />,
  "features/chat/SessionsPage.tsx": <SessionsPage />,
  "features/chat/SkillsMenu.tsx": <SkillsMenu sessionId="s1" skills={[]} busy={false} onSkills={() => Promise.resolve(true)} />,
  "features/chat/use-context-actions.ts": <ChatView sessionId={null} place="page" />,
  "features/chat/use-message-attachments.ts": <ChatView sessionId={null} place="page" />,
  "features/chat/use-queue-actions.ts": <ChatView sessionId={null} place="page" />,
  "features/chat/use-rewind.ts": <ChatView sessionId={null} place="page" />,
  "features/chat/use-session-actions.ts": <ChatView sessionId={null} place="page" />,
  "features/decisions/BulkAnswer.tsx": <BulkAnswerActions projectId="p1" decisions={[]} />,
  "features/decisions/DecisionActions.tsx": <DecisionActions beside={() => undefined} />,
  "features/decisions/WalkActions.tsx": <WalkActions beside={() => undefined} />,
  "features/delegations/use-delegation-actions.ts": <DelegationsPage />,
  "features/drafts/DraftActions.tsx": <DraftActions />,
  "features/drafts/IssueActions.tsx": <IssueActions />,
  "features/findings/FindingActions.tsx": <FindingActions />,
  "features/health/Maintenance.tsx": <Maintenance projectId="p1" />,
  "features/health/use-retention-actions.ts": <Retention projectId="p1" where={asItIs} />,
  "features/sharing/Room.tsx": <RoomPanel projectId="p1" where={asItIs} />,
  "features/sharing/use-sharing.ts": <Sharing projectId="p1" />,
  "features/health/Storage.tsx": <ShiftFolders projectId="p1" archiving={{ can: () => true, ask: () => undefined, lineOf: () => null }} />,
  "features/health/SupportFile.tsx": <SupportFile projectId="p1" />,
  "features/history/HistoryCleanup.tsx": <HistoryCleanup projectId="p1" />,
  "shared/history/DeleteFiled.tsx": (
    <>
      <DeleteFiled projectId="p1" folder="night" title="night" kind={DELETE_KINDS.records} summary={null} opened onClose={() => undefined} />
      <DeleteFiled projectId="p1" folder="night" title="night" kind={DELETE_KINDS.logs} summary={null} opened onClose={() => undefined} />
    </>
  ),
  "features/shifts/DeleteShift.tsx": <AskToDelete projectId="p1" shift={NIGHT} preview={{ name: "night", title: "night", atWork: null, worktrees: [], branches: [], stays: [] }} onClose={() => undefined} onDeleted={() => undefined} onReread={() => undefined} />,
  "features/shifts/ItemActions.tsx": <ItemActions />,
  "features/shifts/contract/ContractActions.tsx": <ContractActions />,
  "features/shifts/ItemMark.tsx": <Offers useChanges={() => { useItemMarks("p1", NIGHT); }} />,
  "features/plans/ManagePlanActions.tsx": <ManagePlanActions />,
  "features/plans/use-default-seat.ts": <PlanPage />,
  "features/plans/use-plan-start.ts": <PlanPage />,
  "features/plans/actions/ContentActions.tsx": <ContentActions />,
  "features/plans/actions/SuggestionActions.tsx": <SuggestionActions />,
  "features/plans/actions/TeamActions.tsx": <TeamActions />,
  "features/plans/board/use-board-actions.ts": <Offers useChanges={() => { useBoardActions(undefined, useBoardChange("p1", "tidy"), [], null); }} />,
  "features/plans/council/CouncilsSection.tsx": <CouncilsSection projectId="p1" planKey="tidy" />,
  "features/plans/council/use-council-actions.ts": <CouncilPage />,
  "features/projects/ProjectsPage.tsx": <ProjectsPage />,
  "features/projects/RemoveProjectDialog.tsx": <ProjectsPage />,
  "features/projects/use-setup-actions.ts": <ProjectsPage />,
  "features/schedules/use-schedule-actions.ts": <SchedulesPage />,
  "features/settings/SettingsActions.tsx": <SettingsActions />,
  "features/shifts/AcceptItems.tsx": <AcceptItems projectId="p1" shift={NIGHT} />,
  "features/shifts/ArchiveShift.tsx": <ArchiveShift projectId="p1" shift={NIGHT} asking={false} onAsking={() => undefined} />,
  "features/shifts/PausedShift.tsx": <PausedShift projectId="p1" shift={NIGHT} />,
  "features/shifts/use-archiving.tsx": <ShiftsPanel projectId="p1" />,
  "features/shifts/StoppingShift.tsx": <StoppingShift projectId="p1" shift={NIGHT} />,
  "features/shifts/WaitingChanges.tsx": <WaitingChanges projectId="p1" shift={NIGHT} />,
  "features/shifts/shift-panels.tsx": <ShiftActions projectId="p1" shift={NIGHT} work={NOBODY} />,
  "shared/catalogs/use-catalog-actions.ts": <Offers useChanges={() => { useCatalogActions(null, [], () => true); }} />,
  "shared/projects/MigrateRecords.tsx": <MigrateRecords project={{ id: "p1", name: "harbor" }} description="Migrate harbor." onDone={() => Promise.resolve()} />,
  "shared/projects/RecordsFolder.tsx": <RecordsFolder>{null}</RecordsFolder>,
  "shared/settings/HistoryRulesActions.tsx": <HistoryRulesActions />,
  "shared/shifts/ResetShift.tsx": <ResetShift projectId="p1" shift="night" />,
  "shared/shifts/Unwatched.tsx": <Unwatched projectId="p1" shiftId="night" />,
  "shared/updates/UpdateActions.tsx": <UpdateActions />,
  "features/control-room/ControlRoomActions.tsx": <ControlRoomActions />,
  "features/control-room/storage/TakingOut.tsx": <Offers useChanges={() => { useTakingOut([], []); }} />,
  "shared/worktrees/RunningActions.tsx": <RunningActions />,
  "shared/worktrees/use-remove-worktree.ts": <Offers useChanges={() => { useRemoveWorktree("p1", []); }} />,
};

const SOURCES = import.meta.glob<string>(["../**/*.{ts,tsx}", "!../**/*.test.{ts,tsx}"], { query: "?raw", import: "default", eager: true });
/** The files that offer a change, by their paths from the app's sources. */
const offering = (): readonly string[] =>
  Object.entries(SOURCES)
    .filter(([, source]) => /\buse(?:List)?Action\(/.test(source) && /ACTION_KINDS\.(?:write|destructive)\b|\b(?:contract|team)Edits\(/.test(source))
    .map(([path]) => new URL(path, "file:///app/").pathname.slice(1));

const CHANGING: readonly ActionKind[] = [ACTION_KINDS.write, ACTION_KINDS.destructive];

/** The catalog, keeping every action it is given, also one that is not available on an empty screen. */
class KeepingCatalog extends ActionCatalog {
  readonly given = new Map<string, ActionDefinition>();
  override register(definition: ActionDefinition): () => void {
    this.given.set(definition.descriptor.key, definition);
    return super.register(definition);
  }
}

const argumentsOf = ({ arguments: flat, jsonSchema }: ActionDescriptor): readonly string[] =>
  Object.keys((jsonSchema as { readonly properties?: Readonly<Record<string, unknown>> } | undefined)?.properties ?? flat.properties);

type ArgumentWords = ReturnType<typeof useArgumentWords>;

/** Whether the card shows an argument under its own name, as it does with one it has no words for. One whose text is empty is not on the card. */
const isBare = (words: ArgumentWords, key: string, name: string): boolean => {
  const { label, text } = words(key, name, { [name]: "given" });
  return text !== "" && label.replaceAll(" ", "").toLowerCase() === name.toLowerCase();
};

describe("the arguments of an agent's change, as the person is asked about them", () => {
  beforeEach(async () => {
    stubFetch(() => new Promise<Response>(() => undefined));
    // In another language than the arguments' own, a name left as it is tells itself from a word.
    await i18n.changeLanguage("ar");
  });
  afterEach(async () => {
    vi.unstubAllGlobals();
    await i18n.changeLanguage("en");
  });

  it("checks every file that offers a change", () => {
    expect([...offering()].sort()).toEqual(Object.keys(PARTS).sort());
  });

  it.each(Object.entries(PARTS))("has words for each argument in %s", async (_, part) => {
    const catalog = new KeepingCatalog();
    const said: { words: ArgumentWords | null } = { words: null };
    const Words = () => {
      said.words = useArgumentWords(null, {});
      return null;
    };
    const router = createMemoryRouter([{ path: "/projects/:projectId/plans/:planKey", element: <>{part}<Words /></> }], { initialEntries: ["/projects/p1/plans/tidy"] });
    renderWithProviders(<RouterProvider router={router} />, { catalog });
    await waitFor(() => { expect(catalog.given.size).toBeGreaterThan(0); });
    const { words } = said;
    if (words === null) throw new Error("the card's words were not read");
    // What only the person's own click makes is never asked about.
    const asked = [...catalog.given.values()].filter(({ descriptor, personOnly }) => personOnly !== true && CHANGING.includes(descriptor.kind));
    const bare = asked.flatMap(({ descriptor }) =>
      argumentsOf(descriptor)
        .filter((name) => !LEFT_OUT.includes(name) && isBare(words, descriptor.key, name))
        .map((name) => `${descriptor.key}: ${name}`),
    );
    expect(bare).toEqual([]);
  });
});
