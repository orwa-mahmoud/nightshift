import { ACTION_KINDS } from "@contracts/catalog";
import { requiredTextArgument, objectSchema } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { findDestinations } from "@shared/delegation/api";
import { isAppPath, REPRESENTATIVE_KEYS } from "@shared/delegation/guidance";
import { useShowPage } from "./place";

/** Finding the place a request means, and taking the person to it. */
export const useGuiding = (): void => {
  const show = useShowPage();

  useAction(
    () => ({
      descriptor: {
        key: REPRESENTATIVE_KEYS.find,
        kind: ACTION_KINDS.read,
        description: "Find the places a request in the person's words may mean: projects, shifts, items, receipts, evidence, decisions, plans, sessions and councils, best first, each with its path and when it happened. Several mean the person picks.",
        arguments: objectSchema({ request: { type: "string", description: "The request, in the person's words." } }, ["request"]),
      },
      run: (args) => findDestinations(requiredTextArgument(args, "request")),
    }),
    [],
  );

  useAction(
    () => ({
      descriptor: {
        key: REPRESENTATIVE_KEYS.go,
        kind: ACTION_KINDS.navigate,
        description: "Take this window to a path of the app, which opens and highlights what it names. With the revision from the last receipt, it is refused when the window moved since.",
        arguments: objectSchema({ path: { type: "string", description: "The destination's path, from a find." } }, ["path"]),
      },
      run: async (args, _signal, onBehalf) => {
        const path = requiredTextArgument(args, "path");
        if (!isAppPath(path)) throw new Error(`${path} is not a path inside the app`);
        const pathname = new URL(path, window.location.origin).pathname;
        await show(path, pathname, onBehalf);
      },
    }),
    [show],
  );
};
