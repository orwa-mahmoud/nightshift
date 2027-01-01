import { ACTION_KINDS } from "@contracts/catalog";
import { CONTROL_ROOM_PATHS, type ControlStopped, type ControlStopRequest } from "@contracts/control-room";
import { QUERY_KEYS } from "@core/constants";
import { sendJson } from "@shared/api/client";
import { useAction } from "@shared/catalog/context";
import { useQueryClient } from "@tanstack/react-query";

/** The catalog action that ends a process of an agent, or the whole agent. */
export const STOP_PROCESS_KEY = "control-room.stop";

const numberArgument = (args: Readonly<Record<string, unknown>>, name: string): number => {
  const value = args[name];
  if (typeof value !== "number") throw new Error(`${name} is a number`);
  return value;
};

/** Ending what an agent is or started, for the person's click and for an agent that asks. */
export const ControlRoomActions = () => {
  const queryClient = useQueryClient();
  useAction(
    () => ({
      descriptor: {
        key: STOP_PROCESS_KEY,
        kind: ACTION_KINDS.destructive,
        description:
          "End a process an agent started, with what is below it, or a whole agent that is not on a shift, with everything it started. It is asked to close; when it still runs afterwards, the outcome is `running`. End it with force only once the person agreed, as it may lose what it has not saved. A program no agent started is refused, and so is the agent of a shift, which is stopped through its shift.",
        arguments: {
          type: "object",
          properties: {
            pid: { type: "number", description: "The process, by its number in the control room." },
            startedAt: { type: "number", description: "When it started, exactly as the control room gives it, so that a later program with the same number is left alone." },
            whole: { type: "boolean", description: "The process begins an agent, and all of that agent ends." },
            force: { type: "boolean", description: "End it at once instead of asking it to close." },
          },
          required: ["pid", "startedAt"],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const request: ControlStopRequest = { pid: numberArgument(args, "pid"), startedAt: numberArgument(args, "startedAt"), whole: args.whole === true, force: args.force === true };
        const stopped = await sendJson<ControlStopped>(CONTROL_ROOM_PATHS.stop, "POST", request);
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.controlRoom });
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.alerts });
        return stopped;
      },
    }),
    [queryClient],
  );
  return null;
};
