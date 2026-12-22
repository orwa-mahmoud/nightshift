import type { BoardDetail } from "@contracts/board";
import { NAMESPACES } from "@core/constants";
import { Anchor, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { projectShiftPath } from "@shared/project-tabs";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

/** What became of the plan a board dispatched: the shift it started as, or why it could not start. */
export const Dispatched = ({ projectId, dispatched }: Readonly<{ projectId: string; dispatched: NonNullable<BoardDetail["dispatched"]> }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const format = useFormat();
  return (
    <Stack gap={4} data-testid="board-dispatched">
      {dispatched.shift !== null && (
        <Text size="sm">
          {t("board.launch.dispatchedAs", { at: format.dateTime(dispatched.at) })}{" "}
          <Anchor component={Link} to={projectShiftPath(projectId, dispatched.shift)} size="sm" dir="auto">
            {dispatched.shift}
          </Anchor>
        </Text>
      )}
      {dispatched.failure !== null && <Text size="sm" c="red">{t("board.launch.failed", { failure: dispatched.failure })}</Text>}
    </Stack>
  );
};
