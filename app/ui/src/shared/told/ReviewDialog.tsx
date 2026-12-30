import { type Seat, seatText } from "@contracts/agents";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Button, SegmentedControl, Stack, Text } from "@mantine/core";
import { seatFrom } from "@shared/agents/seat-from";
import { AgentSelect, EffortSelect, ModelSelect } from "@shared/agents/SeatFields";
import { chatHost, useAgents } from "@shared/agents/use-agents";
import { type SeatParts, seatOfParts, useSeatOffer } from "@shared/agents/use-seat-offer";
import { useFailureText } from "@shared/api/failure";
import { useSessions } from "@shared/chat/api";
import { latestOf } from "@shared/chat/use-project-session";
import { useFormat } from "@shared/format";
import { Dialog } from "@shared/ui/Dialog";
import { DialogFooter } from "@shared/ui/DialogFooter";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { startReview, type ToldOf, useReviewSize } from "./api";

/** The agent that cannot leave out the person's own instruction file. */
const READS_ITS_OWN = "codex";

const SCOPES = { one: "one", every: "every" } as const;

/** The agent the person spoke with last, as the first choice; empty until the agents answered. */
const useFirstSeat = (): SeatParts => {
  const { agents } = useAgents();
  const latest = latestOf(useSessions().data?.sessions ?? []);
  const host = chatHost(agents, latest?.host);
  if (host === null) return { host: "", model: "", effort: "" };
  const seat: Seat = latest?.host === host ? seatFrom(latest) : { host };
  return { host: seatText({ host, ...(seat.connection === undefined ? {} : { connection: seat.connection }) }), model: seat.model ?? "", effort: seat.effort ?? "" };
};

const ReviewForm = ({ of, agent, onStarted, onClose }: Readonly<{ of: ToldOf; agent: string; onStarted: (sessionId: string) => void; onClose: () => void }>) => {
  const { t, i18n } = useTranslation(NAMESPACES.told);
  const { t: tChat } = useTranslation(NAMESPACES.chat);
  const { t: tCommon } = useTranslation();
  const format = useFormat();
  const failure = useFailureText();
  const queryClient = useQueryClient();
  const first = useFirstSeat();
  const [picked, setPicked] = useState<SeatParts | null>(null);
  const [scope, setScope] = useState<string>(SCOPES.one);
  const parts = picked ?? first;
  const offer = useSeatOffer(parts, { use: "chat" });
  const seat = seatOfParts(parts);
  const everyAgent = scope === SCOPES.every;
  const size = useReviewSize(of, everyAgent, seat?.host ?? null);
  const start = useMutation({
    mutationFn: async () => {
      if (seat === null) throw new Error(t("review.noAgent"));
      return startReview({ ...of, ...seat, everyAgent, title: t("review.session"), language: i18n.language });
    },
    onSuccess: ({ sessionId }) => {
      void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSessions });
      onStarted(sessionId);
    },
  });
  const failed = start.error ?? size.error;
  return (
    <Stack gap="md" data-testid="told-review">
      <Text size="sm">{t("review.about")}</Text>
      <Stack gap={4}>
        <Text size="sm" fw={500}>
          {t("review.scope")}
        </Text>
        <SegmentedControl
          aria-label={t("review.scope")}
          value={scope}
          onChange={setScope}
          data={[
            { value: SCOPES.one, label: t("review.scopes.one", { agent }) },
            { value: SCOPES.every, label: t("review.scopes.every") },
          ]}
        />
      </Stack>
      <AgentSelect label={t("review.agent")} offer={offer} onChange={setPicked} empty={t("review.noAgent")} cannot={t("review.cannot")} />
      <ModelSelect label={tChat("model")} offer={offer} onChange={setPicked} />
      <EffortSelect label={tChat("effort")} offer={offer} onChange={setPicked} />
      {seat?.host === READS_ITS_OWN && (
        <Text size="xs" c="dimmed" role="note">
          {t("review.codexOwn")}
        </Text>
      )}
      <DialogFooter
        note={
          failed === null ? (
            size.data !== undefined && (
              <Text size="sm" c="dimmed" data-testid="review-size">
                {t("review.size", { texts: format.number(size.data.texts), tokens: format.compact(size.data.tokens) })}
              </Text>
            )
          ) : (
            <Text size="sm" c="red" role="alert">
              {failure(failed)}
            </Text>
          )
        }
      >
        <Button variant="default" onClick={onClose}>
          {tCommon("actions.cancel")}
        </Button>
        <Button loading={start.isPending} disabled={seat === null || size.data?.texts === 0} onClick={() => { start.mutate(); }}>
          {t("review.start")}
        </Button>
      </DialogFooter>
    </Stack>
  );
};

/** Asks which agent reads what `agent` was told, and says how much that is before it starts. */
export const ReviewDialog = ({ of, agent, opened, onClose, onStarted }: Readonly<{ of: ToldOf; agent: string; opened: boolean; onClose: () => void; onStarted: (sessionId: string) => void }>) => {
  const { t } = useTranslation(NAMESPACES.told);
  return (
    <Dialog opened={opened} onClose={onClose} title={t("review.title")}>
      <ReviewForm of={of} agent={agent} onStarted={onStarted} onClose={onClose} />
    </Dialog>
  );
};
