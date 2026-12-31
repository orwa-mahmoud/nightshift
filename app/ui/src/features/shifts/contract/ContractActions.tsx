import { ACTION_KINDS } from "@contracts/catalog";
import type { ShiftDetail } from "@contracts/shifts";
import { noted } from "@shared/agents/use-seat-asked";
import { projectIdField, requiredTextArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { contractEdits, type ListEditAction, teamEdits } from "@shared/plans/list-edits";
import { projectShiftPath } from "@shared/project-tabs";
import { readShift } from "@shared/records/api";
import { NOBODY_NAMED } from "@shared/team/context";
import { usePlacing } from "@shared/team/use-placing";
import { editShift, readShiftContract } from "../api";
import { READ_CONTRACT, SHIFT_LIST_ACTIONS } from "../item-changes";
import { SHIFT, useListAction } from "../use-list-action";
import { teamOf } from "./team-of";

const OF = "a shift that runs or is paused";
const EDITS: readonly ListEditAction[] = [...contractEdits(SHIFT_LIST_ACTIONS, OF), ...teamEdits(SHIFT_LIST_ACTIONS, { of: OF, reader: READ_CONTRACT, perItem: false })];

/** What an agent reads of a shift above its items: its contract and its gates, each part with its revision, and who works it. */
const told = async (projectId: string, shift: ShiftDetail) => {
  const { opening, sections, gates } = await readShiftContract(projectId, shift.id);
  return { projectId, shiftId: shift.id, link: projectShiftPath(projectId, shift.id), opening, sections, gates, team: teamOf(shift), roles: shift.planned?.roles ?? null };
};

/** Offers an edit that every kind of list takes, on the started shift its arguments name. */
const ShiftEditAction = ({ edit }: Readonly<{ edit: ListEditAction }>) => {
  const { placing } = usePlacing();
  useListAction(edit.key, edit.kind, edit.description, edit.properties, edit.required, async (projectId, shiftId, args) => {
    const now = async () => {
      const shift = await readShift(projectId, shiftId);
      return { team: teamOf(shift) ?? NOBODY_NAMED.team, roles: shift.planned?.roles ?? NOBODY_NAMED.roles };
    };
    const { placed, notes } = placing();
    const shift = await editShift(projectId, shiftId, await edit.editOf(args, now, placed));
    return { shift, notes };
  }, async (projectId, { shift, notes }) => ({ ...(await told(projectId, shift)), ...noted(notes) }));
  return null;
};

/** What a click and a conversation do with the contract, the gates and the agents of a shift that runs or is paused, on every page. */
export const ContractActions = () => {
  useAction(
    () => ({
      descriptor: {
        key: READ_CONTRACT,
        kind: ACTION_KINDS.read,
        description: "Read what a shift goes by, whether it runs, is paused or is over: its contract section by section and its gates, each with its revision, and who works it.",
        projectArgument: "projectId",
        arguments: { type: "object", properties: { projectId: projectIdField(), shiftId: SHIFT }, required: ["projectId", "shiftId"], additionalProperties: false },
      },
      run: async (args) => {
        const projectId = requiredTextArgument(args, "projectId");
        return told(projectId, await readShift(projectId, requiredTextArgument(args, "shiftId")));
      },
    }),
    [],
  );
  return EDITS.map((edit) => <ShiftEditAction key={edit.key} edit={edit} />);
};
