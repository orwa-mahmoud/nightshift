import { ContentActions } from "./actions/ContentActions";
import { SuggestionActions } from "./actions/SuggestionActions";
import { TeamActions } from "./actions/TeamActions";

/** What a click and a conversation do with waiting plans, on every page. */
export const PlanActions = () => (
  <>
    <ContentActions />
    <TeamActions />
    <SuggestionActions />
  </>
);
