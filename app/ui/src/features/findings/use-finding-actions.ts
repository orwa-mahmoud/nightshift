import { ACTION_KINDS } from "@contracts/catalog";
import type { FindingDisposition, OpenFinding } from "@contracts/findings";
import { FINDING_DISPOSITIONS } from "@contracts/findings";
import { QUERY_KEYS } from "@core/constants";
import { enumOf, projectIdField, textArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useQueryClient } from "@tanstack/react-query";
import { closeFinding, keepFinding } from "./api";

export const FINDING_ACTIONS = { close: "finding.close", keep: "finding.keep" } as const;

/** Lets the screen, and an agent through the catalog, close the project's open findings or keep one for later. */
export const useFindingActions = (projectId: string, findings: readonly OpenFinding[]): void => {
  const queryClient = useQueryClient();
  const ids = findings.map((finding) => finding.id);
  const said = findings.map((finding) => `${finding.id}: ${finding.title}`).join(" | ");
  const findingField = { type: "string", enum: enumOf(ids), description: `The finding. ${said}` } as const;
  const changed = () => Promise.all([QUERY_KEYS.findings(projectId), QUERY_KEYS.drafts(projectId), QUERY_KEYS.projectsOverview].map((queryKey) => queryClient.invalidateQueries({ queryKey })));

  useAction(
    () => ({
      descriptor: {
        key: FINDING_ACTIONS.close,
        kind: ACTION_KINDS.write,
        description: "Close an open finding of the project with what became of it. The snag log keeps the disposition and the reason.",
        projectArgument: "projectId",
        arguments: {
          type: "object",
          properties: {
            projectId: projectIdField(projectId),
            findingId: findingField,
            as: { type: "string", enum: [...FINDING_DISPOSITIONS], description: "What became of it." },
            note: { type: "string", description: "The commit, for fixed; the reason, for the others." },
          },
          required: ["projectId", "findingId", "as"],
          additionalProperties: false,
        },
      },
      isAvailable: () => ids.length > 0,
      run: async (args) => {
        const note = textArgument(args.note);
        const result = await closeFinding(projectId, String(args.findingId), { as: args.as as FindingDisposition, ...(note === "" ? {} : { note }) });
        await changed();
        return { open: result.findings.length };
      },
    }),
    [said, projectId],
  );

  useAction(
    () => ({
      descriptor: {
        key: FINDING_ACTIONS.keep,
        kind: ACTION_KINDS.write,
        description: "Keep an open finding for later: it becomes a draft that links its snag log, and leaves the open list. Asked twice, there is one draft.",
        projectArgument: "projectId",
        arguments: { type: "object", properties: { projectId: projectIdField(projectId), findingId: findingField }, required: ["projectId", "findingId"], additionalProperties: false },
      },
      isAvailable: () => ids.length > 0,
      run: async (args) => {
        const result = await keepFinding(projectId, String(args.findingId));
        await changed();
        return result;
      },
    }),
    [said, projectId],
  );
};
