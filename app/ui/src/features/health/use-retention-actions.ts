import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import type { RetentionApplied, RetentionCandidate, RetentionExported, RetentionRestored } from "@contracts/health";
import { QUERY_KEYS } from "@core/constants";
import { projectIdField, requiredTextArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useRecordsName } from "@shared/projects/use-projects";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { projectArguments } from "./health";
import { applyRetention, exportRetention, previewRetention, restoreRetention, retentionKey } from "./retention-api";
import { pathsArgument } from "./sharing-choices";

const PREVIEW_KEY = "retention.preview";
export const APPLY_KEY = "retention.apply";
export const EXPORT_KEY = "retention.export";
export const RESTORE_KEY = "retention.restore";

/** A candidate as an apply or export names it: the path, and what it was when the person saw it. */
const approvalOf = ({ path, fingerprint }: RetentionCandidate) => ({ path, fingerprint });

/** The candidates an assistant's call names, each one of the preview on screen, read loudly. */
const namedCandidates = (value: unknown, candidates: readonly RetentionCandidate[]): RetentionCandidate[] => {
  const named = pathsArgument(value, candidates.map((candidate) => candidate.path));
  return candidates.filter((candidate) => named.includes(candidate.path));
};

interface OnScreen {
  readonly projectId: string;
  /** The candidates of the preview on screen: only these can be named. */
  readonly candidates: readonly RetentionCandidate[];
  /** The shift at work, which holds back every removal. */
  readonly armed: string | null;
  /** Follows a removal that ran. */
  readonly onApplied: () => void;
}

/** What a click and a conversation do with a project's old records, and what the last of each came to. */
export const useRetentionActions = ({ projectId, candidates, armed, onApplied }: OnScreen) => {
  const queryClient = useQueryClient();
  const name = useRecordsName(projectId);
  const records = name === undefined ? "the storage location" : `${name}/`;
  const [applied, setApplied] = useState<RetentionApplied | null>(null);
  const [exported, setExported] = useState<RetentionExported | null>(null);
  const [restored, setRestored] = useState<RetentionRestored | null>(null);
  const paths = candidates.map((candidate) => candidate.path);
  /** The candidates as they are now: one that changes keeps its path, and is approved by what it holds. */
  const standing = candidates.map(({ path, fingerprint }) => `${path} ${fingerprint}`).join("|");
  const refresh = () => Promise.all([retentionKey(projectId), QUERY_KEYS.projectStorage(projectId)].map((queryKey) => queryClient.invalidateQueries({ queryKey })));

  const project = projectIdField(projectId);
  const candidatePaths = (description: string) => ({ type: "array", minItems: 1, items: { type: "string", enum: paths }, description });

  useAction(
    () => ({
      descriptor: {
        key: PREVIEW_KEY,
        kind: ACTION_KINDS.read,
        description: "Preview historical retention: storage by category, the policies and their precedence, each candidate with its rule, dependencies, reason, bytes, Git tracking, effect on other clones and recoverability, and what is kept and why. Changes nothing.",
        projectArgument: "projectId",
        arguments: projectArguments(projectId),
      },
      run: () => queryClient.query({ queryKey: retentionKey(projectId), queryFn: () => previewRetention(projectId) }),
    }),
    [projectId, queryClient],
  );

  useAction(
    () => ({
      descriptor: {
        key: APPLY_KEY,
        kind: ACTION_KINDS.destructive,
        description: "Remove exactly the named candidates of the current retention preview, as it showed them. Each is rechecked under the site lock; one that changed, became unsafe or gained a reference is skipped with its reason. Removal is local: Git history and other clones keep tracked copies.",
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: { type: "object", properties: { projectId: project, paths: candidatePaths("Candidates of the preview to remove.") }, required: ["projectId", "paths"], additionalProperties: false },
      },
      isAvailable: () => paths.length > 0 && armed === null,
      run: async (args) => {
        const answer = await applyRetention(projectId, { approved: namedCandidates(args.paths, candidates).map(approvalOf) });
        setApplied(answer);
        onApplied();
        await refresh();
        return answer;
      },
    }),
    [projectId, standing, armed, queryClient],
  );

  useAction(
    () => ({
      descriptor: {
        key: EXPORT_KEY,
        kind: ACTION_KINDS.write,
        description: `Export retention candidates, the named ones or every one, to a compressed archive in a folder outside ${records}, with a manifest of SHA-256 digests, verified by reading it back. Removes nothing.`,
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: { projectId: project, dir: { type: "string", minLength: 1, description: "The whole path of the folder the archive is written to; ~ is the person's home folder." }, paths: candidatePaths("Candidates to export; left out, every candidate.") },
          required: ["projectId", "dir"],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const dir = requiredTextArgument(args, "dir");
        const answer = await exportRetention(projectId, args.paths === undefined ? { dir } : { dir, approved: namedCandidates(args.paths, candidates).map(approvalOf) });
        setExported(answer);
        await refresh();
        return answer;
      },
    }),
    [projectId, standing, records, queryClient],
  );

  useAction(
    () => ({
      descriptor: {
        key: RESTORE_KEY,
        kind: ACTION_KINDS.write,
        description: "Restore an exported retention archive into the project, verified against its manifest. A file already there is never overwritten.",
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: { type: "object", properties: { projectId: project, archive: { type: "string", minLength: 1, description: "The whole path of the archive an export wrote; ~ is the person's home folder." } }, required: ["projectId", "archive"], additionalProperties: false },
      },
      run: async (args) => {
        const answer = await restoreRetention(projectId, { archive: requiredTextArgument(args, "archive") });
        setRestored(answer);
        await refresh();
        return answer;
      },
    }),
    [projectId, queryClient],
  );

  return { applied, setApplied, exported, setExported, restored, setRestored };
};
