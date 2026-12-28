import type { HeldCall } from "@contracts/catalog";
import { APPROVAL_MODES, ASK_ANSWERS } from "@contracts/catalog";
import type { AnswerAskRequest } from "@contracts/chat";
import { NAMESPACES } from "@core/constants";
import { getDefaultZIndex, Stack, Text } from "@mantine/core";
import { aboutOf } from "@shared/approval/about";
import { useApprovalAnswers } from "@shared/approval/ApprovalAnswers";
import { answerHeld, useOutsideAsks } from "@shared/approval/asks";
import { ChangeDetails } from "@shared/approval/ChangeDetails";
import type { PendingApproval } from "@shared/catalog/catalog";
import { useCatalog, usePendingApprovals } from "@shared/catalog/context";
import { OnBehalfLines } from "@shared/delegation/OnBehalf";
import { Dialog } from "@shared/ui/Dialog";
import { DialogFooter } from "@shared/ui/DialogFooter";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";

/** One change asked about over the app: who asks, what it would change, and the answers. */
const Prompt = ({ ask, sendAnswer }: Readonly<{ ask: HeldCall; sendAnswer: (answer: AnswerAskRequest) => Promise<unknown> }>) => {
  const { t } = useTranslation(NAMESPACES.approval);
  const { t: tDelegation } = useTranslation(NAMESPACES.delegation);
  const { answers, foot, decline } = useApprovalAnswers(ask, sendAnswer);
  const draft = ask.mode === APPROVAL_MODES.draft;
  return (
    // Above every dialog a screen may have open, so an agent's request can always be answered.
    <Dialog opened onClose={decline} size="lg" title={draft ? tDelegation("draft.title") : t("title")} centered zIndex={getDefaultZIndex("max")}>
      <Stack gap="md" data-testid="approval" data-mode={ask.mode}>
        <Text size="sm" c="dimmed">{draft ? tDelegation("draft.body") : t("askedOutside")}</Text>
        <ChangeDetails ask={ask} />
        {ask.onBehalf?.representative != null && <OnBehalfLines onBehalf={ask.onBehalf} />}
        <DialogFooter below={foot}>{answers}</DialogFooter>
      </Stack>
    </Dialog>
  );
};

/** A call an agent in this browser made, which this page alone holds. */
const LocalPrompt = ({ waiting }: Readonly<{ waiting: PendingApproval }>) => {
  const catalog = useCatalog();
  const client = useQueryClient();
  const { call, descriptor, mode } = waiting;
  const about = useQuery({ queryKey: ["approval-about", call.idempotencyKey], queryFn: () => aboutOf(client, call, descriptor, null) });
  // Asked about once what it acts on can be said by name.
  if (about.data === undefined) return null;
  const ask: HeldCall = { callId: "", call, descriptor, mode, about: about.data, sessionId: null, projectId: null, onBehalf: null, at: "" };
  return <Prompt ask={ask} sendAnswer={({ answer }) => catalog.decide(call.idempotencyKey, answer !== ASK_ANSWERS.declined)} />;
};

/**
 * Asks the person, one at a time and over the app, about the changes no conversation asks about: one an
 * agent outside the app wants to make, and a draft a representative prepared, which runs once the
 * person sends it. Only these clicks let it run.
 */
export const ApprovalPrompt = () => {
  const held = useOutsideAsks();
  const pending = usePendingApprovals();
  const [first] = held;
  if (first !== undefined) return <Prompt key={first.callId} ask={first} sendAnswer={(answer) => answerHeld(first.callId, answer)} />;
  const local = pending.find((waiting) => waiting.origin === null && !waiting.forwarded);
  return local === undefined ? null : <LocalPrompt key={local.call.idempotencyKey} waiting={local} />;
};
