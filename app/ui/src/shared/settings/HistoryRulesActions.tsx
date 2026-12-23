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
          "Read the rules that say what History cleanup keeps and drops in a project, in full: the built-in ones or the project's own copy, how that copy differs from the built-in rules, and `extra`, the project's extra rules, which are followed on top of them and win where the two disagree.",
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
          "Save a project's own copy of the history rules in place of the built-in ones, which History cleanup uses from then on. For a small addition use history-rules.save-extra, which leaves the rules in use as they are. Read the rules first and send the whole text back with the person's change in it. The rules decide only what the condensed history keeps: they never approve a deletion, and a `Removed:` line always stays.",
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
        description: "Use the built-in history rules in a project again. A copy Nightshift made is deleted; a file the person keeps elsewhere stays, and so do the extra rules.",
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

  useAction(
    () => ({
      descriptor: {
        key: "history-rules.save-extra",
        kind: ACTION_KINDS.write,
        description:
          "Save a project's extra history rules, all of them, which the next history cleanup follows on top of the rules in use; where the two disagree, an extra rule wins. To add, change or take out one, read the rules first and send the whole of `extra.text` back with the person's change in it. Like the rules in use, they never approve a deletion, and a `Removed:` line always stays.",
        projectArgument: "projectId",
        arguments: argumentsWith({ text: { type: "string", description: "The extra rules, all of them, as Markdown." } }),
      },
      run: (args) => changeHistoryRules(queryClient, projectOf(args), { action: HISTORY_RULES_ACTIONS.saveExtra, text: requiredTextArgument(args, "text") }),
    }),
    [queryClient],
  );

  useAction(
    () => ({
      descriptor: {
        key: "history-rules.remove-extra",
        kind: ACTION_KINDS.destructive,
        description: "Take a project's extra history rules away, all of them. The built-in rules or the project's own copy stay as they are.",
        projectArgument: "projectId",
        arguments: argumentsWith(),
      },
      run: (args) => changeHistoryRules(queryClient, projectOf(args), { action: HISTORY_RULES_ACTIONS.removeExtra }),
    }),
    [queryClient],
  );
  return null;
};
