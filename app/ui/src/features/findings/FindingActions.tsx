import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import type { FindingDisposition } from "@contracts/findings";
import { FINDING_DISPOSITIONS } from "@contracts/findings";
import { QUERY_KEYS } from "@core/constants";
import { projectIdField, requiredTextArgument, textArgument, textListArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useQueryClient } from "@tanstack/react-query";
import { closeFinding, keepFinding } from "./api";

export const FINDING_ACTIONS = { close: "finding.close", keep: "finding.keep", closeMany: "findings.close", keepMany: "findings.keep" } as const;

const PROJECT = projectIdField();
const FINDINGS = { type: "array", items: { type: "string" }, minItems: 1, uniqueItems: true, description: "The findings' ids, as the look-ups and the page give them." } as const;
const FINDING = { type: "string", description: "The finding's id, as the look-ups and the page give it." } as const;

/** What a click and a conversation do with a project's open findings, on every page: close one, or keep it for later. */
export const FindingActions = () => {
  const queryClient = useQueryClient();
  const changed = (projectId: string) => Promise.all([QUERY_KEYS.findings(projectId), QUERY_KEYS.drafts(projectId), QUERY_KEYS.shifts(projectId), QUERY_KEYS.projectsOverview].map((queryKey) => queryClient.invalidateQueries({ queryKey })));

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
            projectId: PROJECT,
            findingId: FINDING,
            as: { type: "string", enum: [...FINDING_DISPOSITIONS], description: "What became of it." },
            note: { type: "string", description: "The commit, for fixed; the reason, for the others." },
          },
          required: ["projectId", "findingId", "as"],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const projectId = requiredTextArgument(args, "projectId");
        const note = textArgument(args.note);
        const result = await closeFinding(projectId, requiredTextArgument(args, "findingId"), { as: args.as as FindingDisposition, ...(note === "" ? {} : { note }) });
        await changed(projectId);
        return { open: result.findings.length };
      },
    }),
    [queryClient],
  );

  useAction(
    () => ({
      descriptor: {
        key: FINDING_ACTIONS.keep,
        kind: ACTION_KINDS.write,
        description: "Keep an open finding for later: it becomes a draft that links its snag log, and leaves the open list. Asked twice, there is one draft.",
        projectArgument: "projectId",
        arguments: { type: "object", properties: { projectId: PROJECT, findingId: FINDING }, required: ["projectId", "findingId"], additionalProperties: false },
      },
      run: async (args) => {
        const projectId = requiredTextArgument(args, "projectId");
        const result = await keepFinding(projectId, requiredTextArgument(args, "findingId"));
        await changed(projectId);
        return result;
      },
    }),
    [queryClient],
  );

  useAction(
    () => ({
      descriptor: {
        key: FINDING_ACTIONS.closeMany,
        kind: ACTION_KINDS.write,
        description: "Close several open findings of the project with the same outcome and the same reason. Each one's snag log keeps both.",
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: { projectId: PROJECT, findingIds: FINDINGS, as: { type: "string", enum: [...FINDING_DISPOSITIONS], description: "What became of them." }, note: { type: "string", description: "The commit, for fixed; the reason, for the others." } },
          required: ["projectId", "findingIds", "as"],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const projectId = requiredTextArgument(args, "projectId");
        const note = textArgument(args.note);
        const ids = textListArgument(args.findingIds, "findingIds");
        // What was closed before a refusal stays closed.
        try {
          for (const id of ids) await closeFinding(projectId, id, { as: args.as as FindingDisposition, ...(note === "" ? {} : { note }) });
        } finally {
          await changed(projectId);
        }
        return { closed: ids.length };
      },
    }),
    [queryClient],
  );

  useAction(
    () => ({
      descriptor: {
        key: FINDING_ACTIONS.keepMany,
        kind: ACTION_KINDS.write,
        description: "Keep several open findings of the project for later: each becomes a draft of its own that links its snag log, and leaves the open list.",
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: { type: "object", properties: { projectId: PROJECT, findingIds: FINDINGS }, required: ["projectId", "findingIds"], additionalProperties: false },
      },
      run: async (args) => {
        const projectId = requiredTextArgument(args, "projectId");
        const ids = textListArgument(args.findingIds, "findingIds");
        try {
          for (const id of ids) await keepFinding(projectId, id);
        } finally {
          await changed(projectId);
        }
        return { kept: ids.length };
      },
    }),
    [queryClient],
  );

  return null;
};
