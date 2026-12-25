import type { PlanChange } from "@contracts/board";
import { BOARD_ERROR_CODES } from "@contracts/board";
import { HTTP_STATUS } from "@contracts/api";
import { NAMESPACES } from "@core/constants";
import { List, Stack } from "@mantine/core";
import { ApiError } from "@shared/api/client";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";
import { refusalOf } from "./api";
import { plainWords } from "@shared/markdown/parse";

/** What changed in the plan since the revision approved for launch: each item added, removed or edited, or the plan above its items. */
export const PlanChanges = ({ changes }: Readonly<{ changes: readonly PlanChange[] }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  return (
    <List size="sm" spacing={2} data-testid="board-plan-changes">
      {changes.map((change) => (
        <List.Item key={`${change.kind}-${change.itemId ?? ""}-${change.title}`} data-kind={change.kind}>
          {change.itemId === null
            ? t(`board.changes.contract.${change.kind}`)
            : t(`board.changes.item.${change.kind}`, { title: plainWords(change.title) })}
        </List.Item>
      ))}
    </List>
  );
};

/**
 * Why a change to the board did not go through. A refusal carries the board as it stands, which
 * the screen now shows: made from an older board, from an older plan, a plan changed since its
 * approval (with what changed), or a representative without a delegation for it. Anything else is
 * the server's own reason or the app's words for the failure.
 */
export const BoardProblem = ({ error }: Readonly<{ error: unknown }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  if (error === null || error === undefined) return null;
  const refusal = refusalOf(error);
  if (refusal !== null) {
    switch (refusal.error) {
      case BOARD_ERROR_CODES.boardChanged:
        return <StateView state={{ kind: "failed", message: t("board.problems.stale") }} />;
      case BOARD_ERROR_CODES.planChanged:
        return <StateView state={{ kind: "failed", message: t("board.problems.planChanged") }} />;
      case BOARD_ERROR_CODES.approvalOutdated:
        return (
          <Stack gap={4}>
            <StateView state={{ kind: "failed", message: t("board.problems.approvalOutdated") }} />
            <PlanChanges changes={refusal.changes} />
          </Stack>
        );
      case BOARD_ERROR_CODES.notAuthorized:
        return <StateView state={{ kind: "failed", message: t("board.problems.notAuthorized", { detail: refusal.detail }) }} />;
    }
  }
  const message = (() => {
    if (!(error instanceof ApiError)) return tCommon("errors.internal");
    if (error.status === HTTP_STATUS.badRequest && error.detail !== undefined) return t("board.problems.refused", { detail: error.detail });
    return tCommon(`errors.${error.code}`);
  })();
  return <StateView state={{ kind: "failed", message }} />;
};
