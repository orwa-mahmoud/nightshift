import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import type { LeftWorktree, WorktreeRemoval } from "@contracts/health";
import { QUERY_KEYS } from "@core/constants";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { takeAnswer } from "../api/take-answer";
import { enumOf, projectIdField, requiredTextArgument, textListArgument } from "../catalog/arguments";
import { useAction } from "../catalog/context";
import { isRemovable, removeWorktree } from "./api";

/** The catalog action that takes a worktree away. */
export const REMOVE_WORKTREE_KEY = "health.remove-worktree";

/** What removing `worktree` is asked with: its folder, and every file that would be lost. */
export const removalOf = (projectId: string, { path, loss }: LeftWorktree) => ({ projectId, path, losing: loss?.files ?? [] });

const isSameSet = (one: readonly string[], other: readonly string[]): boolean => {
  const [named, wanted] = [new Set(one), new Set(other)];
  return named.size === wanted.size && [...named].every((name) => wanted.has(name));
};

/** How the last removal ended: the worktree that went, or what was said of the one that stayed. */
export type Ended = Readonly<{ gone: LeftWorktree }> | Readonly<{ kept: WorktreeRemoval }>;

/** Offers the removal of the `worktrees` a page lists, and says how the last one ended. */
export const useRemoveWorktree = (projectId: string, worktrees: readonly LeftWorktree[]) => {
  const queryClient = useQueryClient();
  const [ended, setEnded] = useState<Ended | null>(null);
  const removable = worktrees.filter(isRemovable);
  useAction(
    () => ({
      descriptor: {
        key: REMOVE_WORKTREE_KEY,
        kind: ACTION_KINDS.destructive,
        description: "Remove a leftover worktree. Its branch and commits stay. One whose work is merged goes when nothing in it would be lost. One that an archived shift left goes with the files only it holds once the person agreed to lose each of them. It is looked at again first, and stays if anything in it changed.",
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: {
            projectId: projectIdField(projectId),
            path: { type: "string", enum: enumOf(removable.map((worktree) => worktree.path)), description: "The worktree's folder." },
            losing: { type: "array", items: { type: "string" }, description: "Every file that would be lost with it, as the list of worktrees names them; empty when there is none." },
          },
          required: ["projectId", "path"],
          additionalProperties: false,
        },
      },
      isAvailable: () => removable.length > 0,
      run: async (args) => {
        const path = requiredTextArgument(args, "path");
        const worktree = removable.find((one) => one.path === path);
        if (worktree === undefined) throw new Error(`path must name a worktree that can be removed, not ${path}`);
        const { loss } = worktree;
        const losing = args.losing === undefined ? [] : textListArgument(args.losing, "losing");
        if (loss !== null && !isSameSet(losing, loss.files)) throw new Error(`losing must name every file that would be lost with ${path}: ${loss.files.join(", ")}`);
        setEnded(null);
        const done = await removeWorktree(projectId, loss === null ? { path } : { path, approval: loss.approval });
        takeAnswer(queryClient, QUERY_KEYS.leftWorktrees(projectId), { worktrees: done.worktrees });
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.projectStorage(projectId) });
        setEnded(done.removed ? { gone: worktree } : { kept: done });
        return done;
      },
    }),
    [projectId, removable.map(({ path, loss }) => `${path} ${loss?.approval ?? ""}`).join("|"), queryClient],
  );
  return { ended, forget: () => { setEnded(null); } };
};
