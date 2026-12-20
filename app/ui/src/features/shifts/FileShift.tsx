import { ACTION_KINDS } from "@contracts/catalog";
import type { ShiftDetail } from "@contracts/shifts";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Button, List, Stack, Text } from "@mantine/core";
import { useAction } from "@shared/catalog/context";
import { useClick } from "@shared/catalog/use-click";
import { parseInline, plainText } from "@shared/markdown/parse";
import { projectShiftPath } from "@shared/project-tabs";
import { ConfirmDialog } from "@shared/ui/ConfirmButton";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { IconArchive } from "@tabler/icons-react";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";
import { fileShift } from "./api";
import { isPaused } from "./standing";

const FILE_KEY = "shift.file";

/** Filing a paused shift for good, a choice apart from going on with it: it says where what is still open will be before anything moves. Nothing for any other shift. */
export const FileShift = ({ projectId, shift }: Readonly<{ projectId: string; shift: ShiftDetail }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  const { call, busy, error } = useClick();
  const [asking, setAsking] = useState(false);
  const paused = isPaused(shift);
  useAction(
    () => ({
      descriptor: {
        key: FILE_KEY,
        kind: ACTION_KINDS.destructive,
        description: "File the open paused shift for good: its unfinished items become drafts, its open decisions and snags go to the project, and its folder moves to the Archive. It cannot be resumed afterwards.",
        on: { projectId, shiftId: shift.id },
        arguments: { type: "object", properties: {}, required: [], additionalProperties: false },
      },
      isAvailable: () => paused,
      // What was carried stays carried when the rest could not be filed, so every list is read again either way.
      run: () =>
        fileShift(projectId, shift.id).then(async (receipt) => {
          // The page follows the shift to the address it has in the Archive.
          await navigate(projectShiftPath(projectId, receipt.shiftId), { replace: true });
          return receipt;
        }).finally(() => {
          for (const queryKey of [QUERY_KEYS.shifts(projectId), QUERY_KEYS.history(projectId), QUERY_KEYS.drafts(projectId), QUERY_KEYS.decisions(projectId), QUERY_KEYS.findings(projectId)]) void queryClient.invalidateQueries({ queryKey });
        }),
    }),
    [projectId, shift.id, paused, queryClient, navigate],
  );
  if (!paused) return null;
  return (
    <Section title={t("file.label")}>
      <Stack gap="sm" data-testid="file-shift">
        <Text size="sm" c="dimmed">
          {t("file.about")}
        </Text>
        <Button variant="default" leftSection={<IconArchive size={16} />} loading={busy !== null} onClick={() => { setAsking(true); }}>
          {t("file.label")}
        </Button>
        {error !== null && <StateView state={{ kind: "failed", message: error }} />}
      </Stack>
      <ConfirmDialog
        opened={asking}
        title={t("file.title", { title: plainText(parseInline(shift.title)) })}
        action={t("file.label")}
        onClose={() => { setAsking(false); }}
        onConfirm={() => { call(FILE_KEY, {}); }}
        body={
          <Stack gap="xs">
            <Text size="sm">{t("file.before")}</Text>
            <List size="sm" spacing={4}>
              <List.Item>{t("file.items", { count: shift.open + shift.stopped })}</List.Item>
              <List.Item>{t("file.decisions")}</List.Item>
              <List.Item>{t("file.snags")}</List.Item>
            </List>
            <Text size="sm">{t("file.after")}</Text>
          </Stack>
        }
      />
    </Section>
  );
};
