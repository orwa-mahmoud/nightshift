import type { ApprovalPolicy } from "@contracts/catalog";
import type { ChangeSessionRequest } from "@contracts/chat";
import { NAMESPACES } from "@core/constants";
import { useAgentTitle } from "@shared/agents/use-agents";
import type { ContextState, WindowOf } from "@shared/chat/context";
import type { ComponentProps } from "react";
import { useTranslation } from "react-i18next";
import { AskMode } from "./AskMode";
import { Composer } from "./Composer";
import { ContextRing } from "./ContextRing";
import { PlanningMenu } from "./PlanningMenu";
import { type RecordChoice, RecordMenu } from "./RecordMenu";
import { type ChatSeat, SeatPicker } from "./SeatPicker";

interface Props extends Omit<ComponentProps<typeof Composer>, "seat" | "mode" | "aside" | "records"> {
  /** The conversation it writes to; null before one is started. */
  readonly openId: string | null;
  /** What the conversation runs on; null while no agent can hold it. */
  readonly seat: ChatSeat | null;
  readonly onSeat: (update: ChangeSessionRequest) => void;
  /** The project whose agents and settings the seat is picked from. */
  readonly projectId: string | null;
  /** Whose records can be attached; null where there are none. */
  readonly recordsOf: { readonly projectId: string; readonly shiftId: string | null } | null;
  readonly onRecord: (choice: RecordChoice) => void;
  /** When its agent asks the person before it does something. */
  readonly askBefore: ApprovalPolicy;
  readonly onAskBefore: (mode: ApprovalPolicy) => void;
  /** How it plans, for a planning conversation; null for any other. */
  readonly planning: Omit<ComponentProps<typeof PlanningMenu>, "sessionId"> | null;
  /** The room the conversation takes in its model's window. */
  readonly room: { readonly context: ContextState; readonly window: WindowOf | null; readonly canCompact: boolean };
}

/** The message box of a conversation, with what it runs on, when it asks, the records it can take and the room it has left. */
export const SeatedComposer = ({ openId, seat, onSeat, projectId, recordsOf, onRecord, askBefore, onAskBefore, planning, room, ...composer }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const agentTitle = useAgentTitle();
  const agent = seat === null ? t("assistant") : agentTitle(seat.host);
  return (
    <Composer
      {...composer}
      {...(recordsOf === null ? {} : { records: <RecordMenu {...recordsOf} onPick={onRecord} disabled={composer.blocked != null} /> })}
      {...(seat === null ? {} : { seat: <SeatPicker seat={seat} projectId={projectId} onChange={onSeat} />, aside: <ContextRing sessionId={openId} agent={agent} {...room} /> })}
      mode={
        <>
          <AskMode sessionId={openId} mode={askBefore} agent={agent} onChange={onAskBefore} />
          {planning !== null && <PlanningMenu sessionId={openId} {...planning} />}
        </>
      }
    />
  );
};
