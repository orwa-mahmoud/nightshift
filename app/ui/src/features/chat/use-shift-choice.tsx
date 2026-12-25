import { type SessionPurpose, SESSION_PURPOSES } from "@contracts/chat";
import { AGENT_ROLES } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { leftToRight } from "@core/direction";
import { Anchor, Select } from "@mantine/core";
import { useProjectShifts } from "@shared/decisions/ask-owner";
import { isOver } from "@shared/shifts/standing";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { shiftFor } from "./session-choice";
import { plainWords } from "@shared/markdown/parse";

interface ShiftChoice {
  /** The shift a new conversation is about; null while there is none. */
  readonly forShift: string | null;
  /** The field that picks one, where a project has several going. */
  readonly field: ReactNode;
  /** Why there is no shift to be about yet; null once there is one, and for a conversation about no shift. */
  readonly missing: ReactNode;
}

/** The shift a new conversation is about. A project alone does not say which, so with several going the person picks. */
export const useShiftChoice = ({ sessionId, purpose, projectId, shiftId }: Readonly<{ sessionId: string | null; purpose: SessionPurpose; projectId: string | undefined; shiftId: string | undefined }>): ShiftChoice => {
  const { t } = useTranslation(NAMESPACES.chat);
  const { t: tCommon } = useTranslation();
  const chooses = sessionId === null && purpose === SESSION_PURPOSES.shift && shiftId === undefined;
  const shifts = useProjectShifts(chooses ? (projectId ?? null) : null);
  const [picked, setPicked] = useState<string | null>(null);
  const going = (shifts.data?.shifts ?? []).filter((shift) => shift.role === AGENT_ROLES.coordinator && !isOver(shift));
  const forShift = shiftFor(shiftId, going, picked);

  const missing = (): ReactNode => {
    if (!chooses || forShift !== null) return null;
    if (shifts.isLoading) return t("shift.loading");
    if (shifts.data === undefined && shifts.isError) {
      return (
        <>
          {t("shift.failed")}{" "}
          <Anchor component="button" type="button" inherit onClick={() => void shifts.refetch()}>
            {tCommon("actions.retry")}
          </Anchor>
        </>
      );
    }
    return going.length === 0 ? t("shift.none") : t("shift.pickFirst");
  };

  const field =
    chooses && going.length > 1 ? (
      <Select
        size="xs"
        label={t("shift.pick")}
        data={going.map((shift) => ({ value: shift.id, label: shift.title === "" ? leftToRight(shift.id) : plainWords(shift.title) }))}
        value={forShift}
        onChange={setPicked}
        allowDeselect={false}
        data-testid="chat-shift-pick"
      />
    ) : null;

  return { forShift, field, missing: missing() };
};
