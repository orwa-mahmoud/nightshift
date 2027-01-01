import { CONTROL_ROOM_PATHS, type ControlRoom } from "@contracts/control-room";
import { QUERY_KEYS } from "@core/constants";
import { SECOND_MS } from "@core/time";
import { getJsonIfKnown } from "@shared/api/client";
import { useQuery } from "@tanstack/react-query";

/** How often the open page looks at the computer again. A hidden page does not look. */
const LOOK_EVERY_MS = 5 * SECOND_MS;

/** The second look, which brings the first processor figures, comes sooner. */
const SECOND_LOOK_MS = 2 * SECOND_MS;

/** Whether the look is the first of this computer, so that its processor figures are still to come. */
export const isFirstLook = (room: ControlRoom): boolean => room.processor.used === null && room.memory.used !== null && room.line.length <= 1;

/** What runs on the whole computer now; null from an older core, which has no such answer. */
export const useControlRoom = () =>
  useQuery({
    queryKey: QUERY_KEYS.controlRoom,
    queryFn: ({ signal }) => getJsonIfKnown<ControlRoom>(CONTROL_ROOM_PATHS.now, signal),
    // What it held when it was last open is long past.
    staleTime: 0,
    refetchInterval: ({ state }) => {
      if (state.data === null) return false;
      return state.data !== undefined && isFirstLook(state.data) ? SECOND_LOOK_MS : LOOK_EVERY_MS;
    },
  });
