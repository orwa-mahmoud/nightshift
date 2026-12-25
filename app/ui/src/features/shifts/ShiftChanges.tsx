import { DIFF_PROBLEMS } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Code, ScrollArea, Stack, Text } from "@mantine/core";
import { usePathInWords } from "@shared/projects/use-shown-path";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";
import { useShiftDiff } from "./api";

/** What the shift changed on its branch, read from Git when the person or an agent asks for it. */
export const ShiftChanges = ({ projectId, shiftId }: Readonly<{ projectId: string; shiftId: string }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const diff = useShiftDiff(projectId, shiftId);
  const written = usePathInWords();
  const data = diff.data;
  return (
    <QueryState isPending={diff.isPending} error={diff.error} hasData={diff.data !== undefined} onRetry={() => void diff.refetch()}>
      {data?.problem?.kind === DIFF_PROBLEMS.noBranch && (
        <Text size="sm" c="dimmed">
          {t("changes.noBranch")}
        </Text>
      )}
      {data?.problem?.kind === DIFF_PROBLEMS.unreadable && <StateView state={{ kind: "failed", message: t("changes.unreadable", { branch: data.problem.branch, folder: written(data.problem.folder ?? "") }) }} />}
      {data?.diff != null && (
        <Stack gap="xs" data-testid="shift-changes">
          <Text size="xs" c="dimmed" dir="ltr">
            {t("changes.range", { branch: data.diff.branch, base: data.diff.base.slice(0, 8) })}
          </Text>
          {data.diff.patch === "" ? (
            <Text size="sm" c="dimmed">
              {t("changes.none")}
            </Text>
          ) : (
            <>
              <Code block dir="ltr">
                {data.diff.stat}
              </Code>
              <ScrollArea.Autosize mah={480}>
                <Code block dir="ltr" style={{ whiteSpace: "pre" }}>
                  {data.diff.patch}
                </Code>
              </ScrollArea.Autosize>
            </>
          )}
        </Stack>
      )}
    </QueryState>
  );
};
