import type { ToolDensity } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { Group, Paper, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { useTranslation } from "react-i18next";
import type { AgentBlock, ThreadItem } from "./chat-thread";
import { ToolCalls } from "./ToolCalls";
import { ReadAloudButton } from "./voice/ReadAloud";

/** What the agent thought, folded away until asked for. Plain text: nothing in it is run or drawn as markup. */
const Thinking = ({ thoughts, live }: Readonly<{ thoughts: readonly string[]; live: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  if (thoughts.length === 0) return null;
  return (
    <details data-testid="chat-thinking">
      <Text component="summary" size="xs" c="dimmed" style={{ cursor: "pointer" }}>
        {live ? t("thread.thinkingNow") : t("thread.thinking")}
      </Text>
      <Text size="xs" c="dimmed" style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere" }} mt={4}>
        {thoughts.join("\n\n")}
      </Text>
    </details>
  );
};

const Agent = ({ block, host, density, readKey }: Readonly<{ block: AgentBlock; host: string; density: ToolDensity; readKey: string | undefined }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const format = useFormat();
  return (
    <Paper p="xs" radius="md" withBorder data-testid="chat-agent" data-live={block.live}>
      <Stack gap={6}>
        <Group justify="space-between" gap="xs" wrap="nowrap">
          <Text size="xs" c="dimmed">
            {t("agent", { host })}
            {block.at === "" ? "" : ` · ${format.dateTime(block.at)}`}
          </Text>
          {!block.live && block.text !== "" && readKey !== undefined && <ReadAloudButton readKey={readKey} text={block.text} />}
        </Group>
        <Thinking thoughts={block.thinking} live={block.live && block.text === ""} />
        {block.text !== "" && (
          <Text size="sm" style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>
            {block.text}
          </Text>
        )}
        <ToolCalls tools={block.tools} density={density} />
      </Stack>
    </Paper>
  );
};

/** A quiet line in the thread: something happened to the conversation, and nobody said it. */
const Note = ({ item }: Readonly<{ item: Extract<ThreadItem, { kind: "note" }> }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const named = (value: string) => (value === "" ? t("thread.theDefault") : value);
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
        <Text size="xs" c="dimmed" style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere" }} mt={4}>
          {item.summary}
        </Text>
      </details>
    );
  }
  const said =
    item.note === "switch"
      ? t(`thread.switch.${item.what}`, { from: named(item.from), to: named(item.to) })
      : item.note === "interrupted"
        ? t("thread.interrupted")
        : item.note === "failed"
          ? t("thread.failed", { text: item.text })
          : item.text;
  return (
    <Text size="xs" c={item.note === "error" || item.note === "failed" ? "red" : "dimmed"} data-testid="chat-note" data-note={item.note} style={{ overflowWrap: "anywhere" }}>
      {said}
    </Text>
  );
};

interface Props {
  readonly items: readonly ThreadItem[];
  /** The agent the conversation runs on now. */
  readonly host: string;
  readonly density: ToolDensity;
  /** The name a finished reply is read aloud under; none where nothing can be read. */
  readonly readKeyOf?: (key: string) => string;
}

/** A conversation as it happened: the person's messages, the agent's work, and what changed along the way. */
export const Thread = ({ items, host, density, readKeyOf }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const format = useFormat();
  return (
    <>
      {items.map((item) => {
        if (item.kind === "person") {
          return (
            <Paper key={item.key} p="xs" radius="md" bg="var(--mantine-primary-color-light)" data-testid="chat-person">
              <Text size="xs" c="dimmed">
                {t("you")} · {format.dateTime(item.at)}
              </Text>
              <Text size="sm" style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>
                {item.text}
              </Text>
            </Paper>
          );
        }
        if (item.kind === "agent") return <Agent key={item.key} block={item} host={host} density={density} readKey={readKeyOf?.(item.key)} />;
        return <Note key={item.key} item={item} />;
      })}
    </>
  );
};
