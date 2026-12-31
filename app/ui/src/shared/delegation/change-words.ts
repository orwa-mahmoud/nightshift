import type { ActionCall, ActionDescriptor } from "@contracts/catalog";
import { isLasting, projectNamedBy } from "@contracts/catalog";
import type { ChangeKind } from "@contracts/delegation";
import { CHANGE_KINDS, DECISION_ACTIONS } from "@contracts/delegation";
import { NAMESPACES } from "@core/constants";
import { useCallback } from "react";
import { useTranslation } from "react-i18next";

/** What each change does, as the words that say it are named. */
const DOES = {
  "decision.answer": "answerDecision",
  "decision.label": "labelDecision",
  "decision.rest-later": "restLater",
  "decision.answer-shown": "answerShown",
  "notice.dismiss": "dismissNotices",
  "draft.save": "saveDraft",
  "draft.move": "moveDraft",
  "draft.to-plan": "draftsToPlan",
  "drafts.drop": "dropDrafts",
  "drafts.issues.bring-in": "importIssues",
  "finding.close": "closeFinding",
  "findings.close": "closeFinding",
  "finding.keep": "keepFinding",
  "findings.keep": "keepFinding",
  "plan.assign": "assignItem",
  "plan.create": "createPlan",
  "plan.add-item": "addItem",
  "plan.change-item": "changeItem",
  "plan.move-item": "moveItem",
  "plan.remove-item": "removeItem",
  "plan.set-gates": "setGates",
  "plan.set-section": "setSection",
  "plan.set-opening": "setOpening",
  "plan.move-section": "moveSection",
  "plan.remove-section": "removeSection",
  "plan.set-shift": "setShift",
  "plan.set-team": "setTeam",
  "plan.set-roles": "setRoles",
  "plan.set-competition": "setCompetition",
  "plan.set-repositories": "setRepositories",
  "plan.set-agent": "setAgent",
  "plan.set-builders-at-once": "setAtOnce",
  "plan.set-commits": "setCommits",
  "plan.rename": "renamePlan",
  "plan.duplicate": "duplicatePlan",
  "plan.delete": "deletePlan",
  "plan.item-to-plan": "itemToPlan",
  "plan.accept-suggestions": "acceptSuggestions",
  "agents.set": "setAgents",
  "plan.start": "startShift",
  "assistant.shift.start": "startShift",
  "board.dispatch": "startShift",
  "board.add": "addProposal",
  "board.revise": "reviseProposal",
  "board.route": "routeProposal",
  "board.state": "proposalState",
  "board.move": "moveProposal",
  "board.workflow": "setStages",
  "board.moveItem": "moveItem",
  "board.accept": "acceptProposal",
  "board.combine": "combineProposals",
  "board.approve": "approvePlan",
  "shift.add-item": "addShiftItem",
  "shift.change-item": "changeShiftItem",
  "shift.move-item": "moveShiftItem",
  "shift.remove-item": "removeShiftItem",
  "shift.item-to-plan": "takeShiftItem",
  "shift.set-gates": "setShiftGates",
  "shift.set-section": "setShiftSection",
  "shift.set-opening": "setShiftOpening",
  "shift.move-section": "moveShiftSection",
  "shift.remove-section": "removeShiftSection",
  "shift.set-team": "setShiftTeam",
  "shift.set-roles": "setShiftRoles",
  "shift.set-agent": "setShiftAgent",
  "shift.set-builders-at-once": "setShiftAtOnce",
  "shift.set-commits": "setShiftCommits",
  "shift.stop": "stopShift",
  "assistant.shift.stop": "stopShift",
  "shift.resume": "resumeShift",
  "shift.message": "messageShift",
  "shift.watch": "watchShift",
  "shift.archive": "archiveShifts",
  "shifts.archive": "archiveShifts",
  "assistant.relay": "relay",
  "assistant.council.convene": "convene",
  "council.start": "convene",
  "assistant.council.join": "joinCouncil",
  "council.join": "joinCouncil",
  "council.decide": "decideCouncil",
  "council.message": "messageCouncil",
  "council.leave": "leaveCouncil",
  "council.participant": "changeParticipant",
  "council.character": "changeParticipant",
  "council.settings": "councilSettings",
  "council.stop": "stopCouncil",
  "council.delete": "deleteCouncils",
  "assistant.shift.prepare": "prepareShift",
  "chat.rewind": "rewindChat",
  "chat.compact": "compactChat",
  "chat.queue.add": "addWaiting",
  "chat.queue.edit": "editWaiting",
  "chat.queue.remove": "removeWaiting",
  "chat.queue.reorder": "moveWaiting",
  "chat.queue.sendNow": "sendWaiting",
  "chat.queue.mode": "waitingMode",
  "chat.queue.clear": "clearWaiting",
  "chat.stop": "stopChat",
  "chat.seat": "chatSeat",
  "chat.attachRecord": "attachRecord",
  "chat.character": "chatCharacter",
  "chat.character.seat": "chatCharacter",
  "chat.skills": "chatSkills",
  "session.rename": "renameChat",
  "session.delete": "deleteChats",
  "project.add": "addProject",
  "project.setup": "setupProject",
  "project.setupWithChoices": "setupProject",
  "project.remove": "removeProject",
  "project.records.change": "changeRecordsFolder",
  "maintenance.clean": "cleanUp",
  "retention.apply": "cleanUp",
  "retention.export": "exportHistory",
  "retention.restore": "restoreHistory",
  "history.organize": "organizeHistory",
  "history.delete-originals": "deleteOriginals",
  "history.delete-logs": "deleteLogs",
  "health.support-file": "saveSupportFile",
  "health.remove-worktree": "removeWorktree",
  "program.shut-down": "shutDownProgram",
  "health.clear-build": "clearBuild",
  "history-rules.save": "changeHistoryRules",
  "history-rules.reset": "resetHistoryRules",
  "history-rules.seen": "compareHistoryRules",
  "history-rules.save-extra": "changeExtraHistoryRules",
  "history-rules.remove-extra": "removeExtraHistoryRules",
  "agent.key.remove": "removeKey",
  "agent.plugin.install": "installPlugin",
  "agent.try": "tryAgent",
  "agent.model.add": "addModel",
  "agent.model.change": "changeModel",
  "agent.model.remove": "removeModel",
  "agent.connection.setDefault": "setDefaultConnection",
  "updates.plugin": "installPlugin",
  "updates.screens": "updateScreens",
  "schedule.add": "addSchedule",
  "schedule.change": "changeSchedule",
  "schedule.run": "runSchedule",
  "schedule.pause": "pauseSchedule",
  "schedule.resume": "resumeSchedule",
  "schedule.remove": "removeSchedule",
  "scheduleAgent.set": "setScheduleAgent",
  "scheduleAgent.reset": "resetScheduleAgent",
  "catalogs.change": "changeCatalog",
  "catalogs.delete": "deleteCatalog",
  "character.create": "createCharacter",
  "character.change": "changeCharacter",
  "character.retire": "retireCharacter",
  "character.restore": "restoreCharacter",
  "character.choose": "chooseCharacter",
  "skill.create": "createSkill",
  "skill.change": "changeSkill",
  "skill.customize": "customizeSkill",
  "skill.import": "importSkill",
  "skill.library.add": "addSkillLibrary",
  "skill.library.remove": "removeSkillLibrary",
  "person.set": "setPerson",
  "attestation.dispute": "dispute",
  "tour.open": "showTour",
} as const;

/** What each change that only the person makes does. None of them can be delegated. */
const ONLY_YOU = {
  "delegation.grant": "letAgentAct",
  "delegation.change": "changeDelegation",
  "delegation.revoke": "revokeDelegation",
  "project.purge": "purgeProject",
  "project.records.accept": "acceptRecordsLink",
  "room.history": "keepRoomHistory",
  "room.promote": "shareRoomRecord",
  "sharing.apply": "changeSharing",
  "sharing.clean": "cleanShared",
  "agent.sign-in": "signInAgent",
  "shift.change.answer": "answerShiftChange",
  "shift.accept-items": "acceptItems",
} as const;

/** Every change the app has words for, so one can be delegated from any page, whichever page makes it. */
export const CHANGES: readonly string[] = Object.keys(DOES);

/** How the key of a shift's reset begins, before the shift's own name. */
const RESETS = "shift.reset.";
/** How the key of a migration of a project's records begins, before the project's own id. */
const MIGRATES = "project.migrate.";

const saidAs = (key: string): (typeof DOES)[keyof typeof DOES] | (typeof ONLY_YOU)[keyof typeof ONLY_YOU] | "resetShift" | "migrateProject" | null => {
  if (key.startsWith(RESETS)) return "resetShift";
  if (key.startsWith(MIGRATES)) return "migrateProject";
  if (Object.hasOwn(ONLY_YOU, key)) return ONLY_YOU[key as keyof typeof ONLY_YOU];
  return Object.hasOwn(DOES, key) ? DOES[key as keyof typeof DOES] : null;
};

/** The actions that write a record or change one, in words for each. */
const NEW_OR_NOT = { "draft.save": { new: "writeDraft", kept: "changeDraft" } } as const;

/** A change in plain words, from its action's key and whether it names a record that is there; one the app has no words for reads as `otherwise`. */
export const useChangeWords = (): ((key: string, otherwise: string, names?: boolean) => string) => {
  const { t } = useTranslation(NAMESPACES.approval);
  return useCallback((key, otherwise, names) => {
    if (names !== undefined && Object.hasOwn(NEW_OR_NOT, key)) return t(`does.${NEW_OR_NOT[key as keyof typeof NEW_OR_NOT][names ? "kept" : "new"]}`);
    const name = saidAs(key);
    return name === null ? otherwise : t(`does.${name}`);
  }, [t]);
};

/** The kind of change an action is, when the person can allow several together. */
export const kindOf = (key: string): ChangeKind | null => (Object.keys(CHANGE_KINDS) as ChangeKind[]).find((kind) => (CHANGE_KINDS[kind] as readonly string[]).includes(key)) ?? null;

/** Whether any of these actions answers one of the person's decisions. */
export const answersDecisions = (actions: readonly string[]): boolean => actions.some((action) => (DECISION_ACTIONS as readonly string[]).includes(action));

/** What saying yes to a call beyond this once would allow; null for what asks each time, or acts on no one project. */
interface Allowable {
  readonly kind: ChangeKind | null;
  readonly projectId: string;
  readonly actions: readonly string[];
  readonly decisions: boolean;
}

export const allowableOf = (call: ActionCall, descriptor: ActionDescriptor, sessionProject: string | null): Allowable | null => {
  const projectId = projectNamedBy(call, descriptor) ?? sessionProject;
  if (isLasting(descriptor) || projectId === null) return null;
  const kind = kindOf(call.key);
  const actions: readonly string[] = kind === null ? [call.key] : CHANGE_KINDS[kind];
  return { kind, projectId, actions, decisions: answersDecisions(actions) };
};
