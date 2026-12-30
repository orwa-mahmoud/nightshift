import { ACTION_KINDS } from "@contracts/catalog";
import { QUERY_KEYS } from "@core/constants";
import { useQueryClient } from "@tanstack/react-query";
import { takeAnswer } from "../api/take-answer";
import { projectIdField, requiredTextArgument } from "../catalog/arguments";
import { useAction } from "../catalog/context";
import { shutDown, SHUT_DOWN_KEY } from "./running";

/** Shutting down a program that runs from a shift's worktree, from whichever page lists it. */
export const RunningActions = () => {
  const queryClient = useQueryClient();
  useAction(
    () => ({
      descriptor: {
        key: SHUT_DOWN_KEY,
        kind: ACTION_KINDS.destructive,
        description: "Shut down a program that runs from the worktree of a shift, with everything it started. It is asked to close; when it still runs afterwards, the answer names it as refused. End it with force only once the person agreed, as it may lose what it has not saved.",
        projectArgument: "projectId",
        arguments: {
          type: "object",
          properties: {
            projectId: projectIdField(),
            id: { type: "string", description: "The running program, by the id the list of what runs gives it." },
            force: { type: "boolean", description: "End it at once instead of asking it to close." },
          },
          required: ["projectId", "id"],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const projectId = requiredTextArgument(args, "projectId");
        const done = await shutDown(projectId, { id: requiredTextArgument(args, "id"), force: args.force === true });
        takeAnswer(queryClient, QUERY_KEYS.running(projectId), { running: done.running });
        // A worktree nothing runs from any more may have become one that can go.
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.leftWorktrees(projectId) });
        return done;
      },
    }),
    [queryClient],
  );
  return null;
};
