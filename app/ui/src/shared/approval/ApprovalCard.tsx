import type { HeldCall } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { OnBehalfLines } from "@shared/delegation/OnBehalf";
import { IconShieldQuestion } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { useApprovalAnswers } from "./ApprovalAnswers";
import { AskFrame } from "./AskFrame";
import { ChangeDetails } from "./ChangeDetails";

/** A change to Nightshift's records the conversation's agent wants to make, asked where the agent works. */
export const ApprovalCard = ({ ask, agent }: Readonly<{ ask: HeldCall; agent: string }>) => {
  const { t } = useTranslation(NAMESPACES.approval);
  const { answers, foot } = useApprovalAnswers(ask);
  return (
    <AskFrame testId="approval" icon={<IconShieldQuestion size={16} aria-hidden />} covers={t("coversRecords", { agent })} answers={answers} foot={foot}>
      <ChangeDetails ask={ask} />
      {ask.onBehalf?.representative != null && <OnBehalfLines onBehalf={ask.onBehalf} />}
    </AskFrame>
  );
};
