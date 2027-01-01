import type { AgentSession, SessionPointer } from "@contracts/agent-sessions";
import { SESSION_POINTERS } from "@contracts/agent-sessions";
import { DESTINATION_KINDS } from "@contracts/delegation";
import { NAMESPACES } from "@core/constants";
import { isoOf } from "@core/time";
import { useFormat } from "@shared/format";
import { projectRecordPath, projectShiftPath } from "@shared/project-tabs";
import { useCallback, useMemo } from "react";
import { useTranslation } from "react-i18next";

/** What is said of a session wherever it is shown. */
export const useSessionWords = () => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const format = useFormat();
  const dateTime = useCallback((at: number | null): string => format.dateTime(at === null ? null : isoOf(at)), [format]);
  return useMemo(
    () => ({
      title: ({ title }: AgentSession): string => title ?? t("storage.untitled"),
      project: ({ project }: AgentSession): string => project?.name ?? t("storage.folder.unknown"),
      size: ({ bytes }: AgentSession): string => (bytes === null ? t("storage.shared") : format.bytes(bytes)),
      used: ({ usedAt }: AgentSession): string => dateTime(usedAt),
    }),
    [t, format, dateTime],
  );
};

/** The page of what points to a session. */
export const pointerPath = ({ kind, projectId, id }: SessionPointer): string =>
  kind === SESSION_POINTERS.shift ? projectShiftPath(projectId, id) : projectRecordPath(projectId, "decisions", DESTINATION_KINDS.decision, id);
