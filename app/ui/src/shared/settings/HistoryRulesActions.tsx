import { ACTION_KINDS, type ArgumentField, type ArgumentSchema } from "@contracts/catalog";
import { HISTORY_RULES_ACTIONS } from "@contracts/templates";
import { useQueryClient } from "@tanstack/react-query";
import { projectIdField, requiredTextArgument } from "../catalog/arguments";
import { useAction } from "../catalog/context";
import { changeHistoryRules, readHistoryRules } from "./history-rules";

/** The arguments of an action on one project's rules: the project, and what else it needs. */
const argumentsWith = (more: Readonly<Record<string, ArgumentField>> = {}): ArgumentSchema => ({
  type: "object",
  properties: { projectId: projectIdField(), ...more },
  required: ["projectId", ...Object.keys(more)],
  additionalProperties: false,
});

const projectOf = (args: Readonly<Record<string, unknown>>): string => requiredTextArgument(args, "projectId");

/** What the panel in Settings does with a project's history rules, for a conversation on any page. */
export const HistoryRulesActions = () => {
  const queryClient = useQueryClient();

  useAction(
    () => ({
      descriptor: {
        key: "history-rules.read",
        kind: ACTION_KINDS.read,
        description:
          "Read the rules that say what History cleanup keeps and drops in a project, in full: the built-in ones or the project's own copy, and how that copy differs from the built-in rules.",
        projectArgument: "projectId",
        arguments: argumentsWith(),
      },
      run: (args) => readHistoryRules(projectOf(args)),
    }),
    [],
  );

  useAction(
    () => ({
      descriptor: {
        key: "history-rules.save",
        kind: ACTION_KINDS.write,
        description:
          "Save a project's own history rules, which History cleanup uses from then on. Read them first and send the whole text back with the person's change in it. The rules decide only what the condensed history keeps: they never approve a deletion, and a `Removed:` line always stays.",
        projectArgument: "projectId",
        arguments: argumentsWith({ text: { type: "string", description: "The rules in full, as Markdown." } }),
      },
      run: (args) => changeHistoryRules(queryClient, projectOf(args), { action: HISTORY_RULES_ACTIONS.save, text: requiredTextArgument(args, "text") }),
    }),
    [queryClient],
  );

  useAction(
    () => ({
      descriptor: {
        key: "history-rules.reset",
        kind: ACTION_KINDS.destructive,
        description: "Use the built-in history rules in a project again. A copy Nightshift made is deleted; a file the person keeps elsewhere stays.",
        projectArgument: "projectId",
        arguments: argumentsWith(),
      },
      run: (args) => changeHistoryRules(queryClient, projectOf(args), { action: HISTORY_RULES_ACTIONS.reset }),
    }),
    [queryClient],
  );

  useAction(
    () => ({
      descriptor: {
        key: "history-rules.seen",
        kind: ACTION_KINDS.write,
        description: "Note that the person has compared their history rules with the built-in ones as they are now, once they say so. The rules stay as they are; the notice ends until the built-in ones change again.",
        projectArgument: "projectId",
        arguments: argumentsWith(),
      },
      run: (args) => changeHistoryRules(queryClient, projectOf(args), { action: HISTORY_RULES_ACTIONS.seen }),
    }),
    [queryClient],
  );
  return null;
};
