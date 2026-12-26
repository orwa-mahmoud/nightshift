import { NAMESPACES } from "@core/constants";
import { Anchor, Text } from "@mantine/core";
import { useAgentTitle, useModelName } from "@shared/agents/use-agents";
import { useConnectionLabel } from "@shared/agents/use-seat-name";
import { usePlainView } from "@shared/characters/characters";
import type { BlockContext } from "@shared/markdown/Blocks";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { ApprovalNote } from "./ApprovalNote";
import type { ThreadItem } from "./chat-thread";
import { PlanText } from "./PlanCard";
import { SignInNote } from "./SignInNote";
import { TrustNote } from "./TrustNote";

type ChatT = TFunction<typeof NAMESPACES.chat>;

type NoteItem = Extract<ThreadItem, { kind: "note" }>;

/** The character the agent acts as from here, or that it acts as none. */
const characterText = (t: ChatT, item: Extract<NoteItem, { note: "character" }>): string =>
  item.character === null ? t("thread.character.none") : t("thread.character.now", { name: item.name ?? item.character });

/** The names a note gives what switched: an agent by its title, a connection by the person's name for it, a model by the name its agent lists. */
interface Names {
  readonly agent: (host: string) => string;
  readonly connection: (id: string) => string;
  readonly model: (id: string) => string;
}

/** What a plain note says: the part that switched, that the turn was interrupted or failed, or its own text. */
const noteText = (t: ChatT, item: Exclude<NoteItem, { note: "compaction" | "character" | "rewind" | "signIn" | "trust" | "approval" | "planning" | "plan" }>, names: Names): string => {
  const named = (value: string) => {
    if (value === "") return t("thread.theDefault");
    if (item.note !== "switch") return value;
    switch (item.what) {
      case "host":
        return names.agent(value);
      case "connection":
        return names.connection(value);
      case "model":
        return names.model(value);
      default:
        return value;
    }
  };
  switch (item.note) {
    case "switch":
      return t(`thread.switch.${item.what}`, { from: named(item.from), to: named(item.to) });
    case "interrupted":
      return t("thread.interrupted");
    case "failed":
      return t("thread.failed", { text: item.text });
    default:
      return item.text;
  }
};

/**
 * The agent began acting as a character, or as none, under the name the character had then. In
 * plain view the line names the agent and model instead, and nothing of the character.
 */
const CharacterNote = ({ item }: Readonly<{ item: Extract<NoteItem, { note: "character" }> }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const plain = usePlainView();
  const title = useAgentTitle();
  const model = useModelName();
  const seat = [title(item.host), ...(item.model === null || item.model === "" ? [] : [model(item.model)])].join(" · ");
  const said = plain ? t("thread.character.plain", { seat }) : characterText(t, item);
  return (
    <Text size="xs" c="dimmed" data-testid="chat-note" data-note="character" data-character={plain ? undefined : (item.character ?? "")} style={{ overflowWrap: "anywhere" }}>
      {said}
    </Text>
  );
};

/** How the agent plans from here: in its plan mode or out of it, and with which skills. */
const PlanningNote = ({ item: { planMode, skills } }: Readonly<{ item: Extract<NoteItem, { note: "planning" }> }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const names = { skills: skills.map(({ key }) => key).join(", ") };
  const withSkills = planMode ? "both" : "skills";
  const alone = planMode ? "planMode" : "none";
  return (
    <Text size="xs" c="dimmed" data-testid="chat-note" data-note="planning" style={{ overflowWrap: "anywhere" }}>
      {t(`thread.planning.${skills.length === 0 ? alone : withSkills}`, names)}
    </Text>
  );
};

/** The plan the person accepted, kept in full: it is what the agent goes on from. */
const AcceptedPlan = ({ plan, links }: Readonly<{ plan: string; links: BlockContext }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  return (
    <details open data-testid="chat-note" data-note="plan">
      <Text component="summary" size="xs" c="dimmed" style={{ cursor: "pointer" }} mb={4}>
        {t("plan.accepted")}
      </Text>
      <PlanText plan={plan} links={links} />
    </details>
  );
};

/** A quiet line in the thread: something happened to the conversation, and nobody said it. */
export const ThreadNote = ({ item, host, connection, links, onOpenSession }: Readonly<{ item: NoteItem; host: string; connection: string | null; links: BlockContext; onOpenSession: ((sessionId: string) => void) | undefined }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const agent = useAgentTitle();
  const model = useModelName();
  const connectionLabel = useConnectionLabel();
  if (item.note === "compaction") {
    return item.summary === "" ? (
      <Text size="xs" c="dimmed" data-testid="chat-note" data-note="compaction">
        {t("thread.compacted")}
      </Text>
    ) : (
      <details data-testid="chat-note" data-note="compaction">
        <Text component="summary" size="xs" c="dimmed" style={{ cursor: "pointer" }}>
          {t("thread.compacted")}
        </Text>
        <Text size="xs" c="dimmed" dir="auto" style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere" }} mt={4}>
          {item.summary}
        </Text>
      </details>
    );
  }
  if (item.note === "signIn") return <SignInNote host={host} connection={connection} links={links} />;
  if (item.note === "trust") return <TrustNote host={host} folder={item.folder} command={item.command} />;
  if (item.note === "character") return <CharacterNote item={item} />;
  if (item.note === "approval") return <ApprovalNote item={item} />;
  if (item.note === "planning") return <PlanningNote item={item} />;
  if (item.note === "plan") return <AcceptedPlan plan={item.plan} links={links} />;
  if (item.note === "rewind") {
    return (
      <Text size="xs" c="dimmed" data-testid="chat-note" data-note="rewind" data-how={item.how} style={{ overflowWrap: "anywhere" }}>
        {t(`thread.rewind.${item.how}`)}{" "}
        {onOpenSession !== undefined && (
          <Anchor component="button" type="button" size="xs" onClick={() => { onOpenSession(item.from); }}>
            {t("thread.rewind.open")}
          </Anchor>
        )}
      </Text>
    );
  }
  const said = noteText(t, item, { agent, connection: (id) => connectionLabel(host, id), model });
  return (
    <Text size="xs" c={item.note === "error" || item.note === "failed" ? "red" : "dimmed"} data-testid="chat-note" data-note={item.note} style={{ overflowWrap: "anywhere" }}>
      {said}
    </Text>
  );
};
