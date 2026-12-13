import { NAMESPACES } from "@core/constants";
import { Text, Timeline } from "@mantine/core";
import { useFormat } from "@shared/format";
import { Inlines } from "@shared/markdown/Blocks";
import { parseInline } from "@shared/markdown/parse";
import { useTranslation } from "react-i18next";

/** One line of a shift log: when it happened, what happened, and what else the line says. */
export interface LogEntry {
  /** The time as the log writes it; null for a line that carries none. */
  readonly at: string | null;
  readonly what: string;
  readonly more: readonly string[];
}

const TIMED = /^(?:[-*]\s+)?(\d{4}-\d{2}-\d{2}[ T]\d{2}:\d{2}(?::\d{2})?(?:\s\(UTC[+-]\d{2}:\d{2}\)|Z)?)\s+[·—–-]\s+(.*)$/;
const SEPARATOR = " · ";
const BULLET = /^[-*]\s+/;

/** A shift log's lines as its moments, oldest first as written. A line without a time stays with the moment above it. */
export const logEntries = (lines: readonly string[]): readonly LogEntry[] => {
  const entries: { at: string | null; what: string; more: string[] }[] = [];
  for (const raw of lines) {
    const line = raw.trim();
    if (line === "" || line.startsWith("#")) continue;
    const timed = TIMED.exec(line);
    if (timed !== null) {
      const [what = "", ...more] = (timed[2] ?? "").split(SEPARATOR);
      entries.push({ at: timed[1] ?? null, what, more });
      continue;
    }
    const last = entries.at(-1);
    if (last === undefined || raw.trimStart() === raw) entries.push({ at: null, what: line.replace(BULLET, ""), more: [] });
    else last.more.push(line.replace(BULLET, ""));
  }
  return entries;
};

/** A shift log as a timeline: one moment a line, its time first, never the log's own text in a block. */
export const ShiftLogView = ({ lines }: Readonly<{ lines: readonly string[] }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const format = useFormat();
  const entries = logEntries(lines);
  if (entries.length === 0) {
    return (
      <Text size="sm" c="dimmed">
        {t("log.empty")}
      </Text>
    );
  }
  return (
    <Timeline bulletSize={12} lineWidth={2} active={entries.length - 1} data-testid="shift-log">
      {entries.map((entry, index) => (
        <Timeline.Item key={index} data-testid="log-entry" title={<Text size="sm" fw={500} style={{ overflowWrap: "anywhere" }}><Inlines inline={parseInline(entry.what)} /></Text>}>
          {entry.more.map((part, at) => (
            <Text key={at} size="sm" c="dimmed" style={{ overflowWrap: "anywhere" }}>
              <Inlines inline={parseInline(part)} />
            </Text>
          ))}
          {entry.at !== null && (
            <Text size="xs" c="dimmed" mt={2} style={{ fontVariantNumeric: "tabular-nums" }}>
              {format.dateTime(entry.at)}
            </Text>
          )}
        </Timeline.Item>
      ))}
    </Timeline>
  );
};
