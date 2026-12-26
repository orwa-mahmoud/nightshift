import { PERMISSION_DECISIONS } from "@contracts/chat";
import { NAMESPACES } from "@core/constants";
import { Box, Button, Stack, Text, Textarea } from "@mantine/core";
import { AskFrame } from "@shared/approval/AskFrame";
import { type BlockContext, Blocks } from "@shared/markdown/Blocks";
import { parseBlocks } from "@shared/markdown/parse";
import { StateView } from "@shared/ui/StateView";
import { IconListCheck } from "@tabler/icons-react";
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { useAnswer } from "./use-answer";

const ICON = 16;
/** How tall a plan grows before it scrolls on its own, so its start and the answers are both in sight in the panel. */
const PLAN_MAX_HEIGHT = "34dvh";

/** A plan as its agent wrote it. */
export const PlanText = ({ plan, links }: Readonly<{ plan: string; links: BlockContext }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const written = useMemo(() => parseBlocks(plan), [plan]);
  if (plan.trim() === "") return <Text size="sm" c="dimmed">{t("plan.empty")}</Text>;
  return <div style={{ overflowWrap: "anywhere" }}><Blocks blocks={written} context={links} /></div>;
};

/** The plan an agent in its plan mode puts to the person: accepted, or sent back with what to change. */
export const PlanCard = ({ sessionId, requestId, plan, agent, links }: Readonly<{ sessionId: string; requestId: string; plan: string; agent: string; links: BlockContext }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const { send, sent, error } = useAnswer(sessionId, requestId);
  /** Whether the person is saying what to change. */
  const [isChanging, setIsChanging] = useState(false);
  const [change, setChange] = useState("");
  const words = change.trim();
  return (
    <AskFrame
      testId="chat-plan"
      icon={<IconListCheck size={ICON} aria-hidden />}
      covers={t("plan.covers", { agent })}
      answers={
        <>
          <Button size="sm" variant="default" loading={sent === PERMISSION_DECISIONS.deny} disabled={sent !== null} onClick={() => { if (isChanging) send(PERMISSION_DECISIONS.deny, words === "" ? {} : { message: words }); else setIsChanging(true); }}>
            {t(isChanging ? "plan.sendChange" : "plan.change")}
          </Button>
          <Button size="sm" loading={sent === PERMISSION_DECISIONS.allow} disabled={sent !== null || words !== ""} onClick={() => { send(PERMISSION_DECISIONS.allow); }}>
            {t("plan.accept")}
          </Button>
        </>
      }
      foot={error !== null && <StateView state={{ kind: "failed", message: error }} />}
    >
      <Stack gap="sm">
        <Box mah={PLAN_MAX_HEIGHT} style={{ overflowY: "auto" }}>
          <PlanText plan={plan} links={links} />
        </Box>
        {isChanging && <Textarea ref={(field) => { if (change === "") field?.focus(); }} label={t("plan.whatToChange")} value={change} onChange={(event) => { setChange(event.currentTarget.value); }} dir={change === "" ? undefined : "auto"} autosize minRows={1} maxRows={6} />}
      </Stack>
    </AskFrame>
  );
};
