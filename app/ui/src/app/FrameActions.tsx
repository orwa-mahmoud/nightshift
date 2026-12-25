import { ACTION_KINDS } from "@contracts/catalog";
import { useAction, useCatalog } from "@shared/catalog/context";
import { useAskBefore, useSettings, useUpdateSettings } from "@shared/settings/use-settings";
import { useEffect } from "react";
import { useLocation, useNavigate } from "react-router";
import { NAV_ENTRIES } from "./nav";
import { usePersonActions } from "./person-actions";
import { useVoiceActions } from "./voice-actions";
import { useLookActions } from "./look-actions";
import { usePlaceActions } from "./place-actions";

/** How long an action waits for the screen to show what it changed. */
const SHOW_TIMEOUT_MS = 2_000;
const SHOW_STEP_MS = 10;

export const until = async (done: () => boolean, failure: string): Promise<void> => {
  // By the clock: a browser slows the timers of a tab nobody sees.
  const end = performance.now() + SHOW_TIMEOUT_MS;
  while (performance.now() < end) {
    if (done()) return;
    await new Promise((resolve) => setTimeout(resolve, SHOW_STEP_MS));
  }
  if (!done()) throw new Error(failure);
};

/**
 * The frame's own actions: go to a page, move or hide the dock, theme, language and the rest of the look.
 * The dock and the settings page call these same actions, so a click and an agent's call take one path.
 */
export const FrameActions = () => {
  const catalog = useCatalog();
  const navigate = useNavigate();
  const location = useLocation();
  const settings = useSettings();
  const update = useUpdateSettings();
  const current = settings.data?.settings;

  const askBefore = useAskBefore();
  useEffect(() => { catalog.setPolicy(askBefore); }, [catalog, askBefore]);

  useEffect(() => {
    catalog.setStateSource(() => ({
      path: location.pathname,
      theme: current?.theme ?? null,
      language: current?.language ?? null,
      dock: current ? { side: current.dock.side, visibility: current.dock.visibility } : null,
    }));
  }, [catalog, location.pathname, current]);

  useAction(
    () => ({
      descriptor: {
        key: "app.go",
        kind: ACTION_KINDS.navigate,
        description: "Go to one of the app's pages.",
        arguments: {
          type: "object",
          properties: { page: { type: "string", enum: NAV_ENTRIES.map((entry) => entry.id), description: "The page to show." } },
          required: ["page"],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const entry = NAV_ENTRIES.find((candidate) => candidate.id === args.page);
        if (entry === undefined) throw new Error(`no page ${String(args.page)}`);
        await navigate(entry.path);
        // The call is done once the screen shows the page, so its receipt reports where things are.
        await until(() => catalog.state().path === entry.path, `the page ${entry.id} did not open`);
      },
    }),
    [navigate, catalog],
  );

  usePersonActions();
  usePlaceActions(update.mutateAsync);
  useLookActions(update.mutateAsync, settings.data?.hasOwnBackground);
  useVoiceActions(update.mutateAsync);

  return null;
};
