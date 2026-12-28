import { API_PATHS } from "@contracts/api";
import { ACTION_KINDS } from "@contracts/catalog";
import { type ProjectsResponse, PROJECT_STATES } from "@contracts/projects";
import { type ShiftsResponse, SHIFT_PATHS, AGENT_ROLES, SHIFT_STATES } from "@contracts/shifts";
import { getJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { textArgument, objectSchema } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { REPRESENTATIVE_KEYS, shiftOnPage, shiftPagePath } from "@shared/delegation/guidance";
import { projectNames } from "@shared/project-names";
import { requiredProject } from "@shared/projects/use-projects";
import { useLocation } from "react-router";
import { SHIFT, useShowPage } from "./place";

/** What of a shift is shown: its work as a list or on the Floor, or what it came to, which its own page opens with. */
const SHIFT_VIEWS = { list: "list", floor: "floor", results: "results" } as const;

/** Every shift now at work, of one project or of them all. */
const liveShifts = async (projectId: string): Promise<readonly { readonly projectId: string; readonly project: string; readonly shiftId: string; readonly title: string }[]> => {
  const list = await getJson<ProjectsResponse>(API_PATHS.projects);
  const names = projectNames(list.projects);
  const asked = (projectId === "" ? list.projects : [requiredProject(list, projectId)]).filter((project) => project.state === PROJECT_STATES.ready);
  const shifts = await Promise.all(asked.map(async (project) => (await getJson<ShiftsResponse>(fillPath(SHIFT_PATHS.shifts, { projectId: project.id }))).shifts.filter((shift) => shift.state === SHIFT_STATES.armed && shift.role === AGENT_ROLES.coordinator).map((shift) => ({ projectId: project.id, project: names.get(project.id) ?? project.name, shiftId: shift.id, title: shift.title }))));
  return shifts.flat();
};

/** Showing a shift from any page. */
export const useShiftViews = (): void => {
  const { pathname } = useLocation();
  const show = useShowPage();

  useAction(
    () => ({
      descriptor: {
        key: REPRESENTATIVE_KEYS.showShift,
        kind: ACTION_KINDS.navigate,
        description: "Show a shift from any page, when the person asks to see it: its results, what it came to, also when it is over and they look at its Floor; its list; or the Floor, the same work in 3D. Left out, the shift is the one on their page, else the only one live; with several live nothing moves and the answer lists them, so ask which one.",
        arguments: objectSchema({ view: { type: "string", enum: Object.values(SHIFT_VIEWS), description: "results for what it came to, list for its work, or floor." }, projectId: { type: "string", description: "The shift's project, by id, when they named one." }, shiftId: SHIFT }, ["view"]),
      },
      run: async (args, _signal, onBehalf) => {
        const floor = args.view === SHIFT_VIEWS.floor;
        const shiftId = textArgument(args.shiftId);
        const projectId = textArgument(args.projectId);
        const here = shiftOnPage(pathname);
        if (shiftId !== "" && projectId === "") throw new Error("projectId must name the shift's project");
        const onPage = projectId === "" || projectId === here?.projectId ? here : null;
        const named = shiftId === "" ? onPage : { projectId, shiftId };
        const live = named === null ? await liveShifts(projectId) : [];
        const only = live.length === 1 ? live[0] : undefined;
        const shift = named ?? only;
        if (shift === undefined) return { shown: null, live: live.map(({ project, title, ...each }) => ({ project, title, link: shiftPagePath(each.projectId, each.shiftId, floor) })) };
        const path = shiftPagePath(shift.projectId, shift.shiftId, floor);
        await show(path, path, onBehalf);
        return { shown: path };
      },
    }),
    [pathname, show],
  );
};
