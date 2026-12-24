import { useConversations } from "./use-conversations";
import { useCouncils } from "./use-councils";
import { useGuiding } from "./use-guiding";
import { useShiftReports } from "./use-shift-reports";
import { useShiftViews } from "./use-shift-views";
import { useShiftWork } from "./use-shift-work";

/**
 * What a representative finds, guides and works with, on every page. Each names the project, shift
 * and session it is for, and goes through the same catalog as a click, so the delegations decide an
 * agent's call when it would run. A replay dispatches nothing: there, only finding, reading and guiding stay.
 */
export const RepresentativeActions = () => {
  useGuiding();
  useConversations();
  useCouncils();
  useShiftWork();
  useShiftReports();
  useShiftViews();
  return null;
};
