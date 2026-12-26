import { SHIFT_PLACES, type ShiftPlace } from "@contracts/shifts";
import { useProjectTrail } from "@shared/projects/project-trail";

/** The way back up from a shift's page: to the project's Archive once the shift is filed there, else to its Shifts. */
export const useShiftTrail = (projectId: string, place: ShiftPlace | undefined) => useProjectTrail(projectId, place === SHIFT_PLACES.filed ? "archive" : "shifts");
