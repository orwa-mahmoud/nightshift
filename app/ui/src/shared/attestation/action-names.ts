import { NAMESPACES } from "@core/constants";
import { PROJECT_SETTINGS, useRuleSettings } from "@shared/settings/rules";
import { useTranslation } from "react-i18next";
import { useVerification } from "./verification";

/** The actions Nightshift itself records or weighs, by the name each is signed under, with its words. */
const WORDS = {
  "plan.proposed": "planProposed",
  "plan.approved": "planApproved",
  "plan.started": "planStarted",
  "plan.continued": "planContinued",
  "plan.reviewed": "planReviewed",
  "decision.approve": "decisionApproved",
  "decision.reject": "decisionRejected",
  "decision.answer": "decisionAnswered",
  "decision.follow-up": "decisionFollowUp",
  "decision.later": "decisionLater",
  "decision.ignore": "decisionIgnored",
  "decision.record": "decisionRecorded",
  "review.accept": "reviewAccepted",
  "review.send-back": "reviewSentBack",
  "action.dispute": "dispute",
} as const;
type KnownAction = keyof typeof WORDS;

const isKnown = (action: string): action is KnownAction => action in WORDS;

/** The setting that names the actions a project wants signed. */
export const SIGNED_SETTING = "signing.require";

/** An action in the person's words; one the project named itself stays as it is. */
export const useActionName = (): ((action: string) => string) => {
  const { t } = useTranslation(NAMESPACES.attestation);
  return (action) => (isKnown(action) ? t(`actionNames.${WORDS[action]}`) : action);
};

/** The names an agent may be asked to sign in this project: those its rules want signed, those on record, and Nightshift's own. */
export const useSignableActions = (projectId: string): readonly string[] => {
  const required = useRuleSettings(projectId, PROJECT_SETTINGS).data?.settings.find((setting) => setting.name === SIGNED_SETTING)?.value;
  const recorded = useVerification(projectId).data?.actions ?? [];
  const wanted = Array.isArray(required) ? required.filter((name): name is string => typeof name === "string") : [];
  return [...new Set([...wanted, ...recorded.map((action) => action.payload.action), ...Object.keys(WORDS)])];
};
