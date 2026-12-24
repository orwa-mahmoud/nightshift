import { NAMESPACES } from "@core/constants";
import { Text, Timeline } from "@mantine/core";
import { useFormat } from "@shared/format";
import { InlineText } from "@shared/markdown/InlineText";
import { lineRest } from "@shared/markdown/parse";
import { withKeys } from "@shared/ui/keys";
import { memo } from "react";
import { useTranslation } from "react-i18next";

/** One line of a shift log: when it happened, what happened, and what else the line says. */
export interface LogEntry {
  /** The time as the log writes it; null for a line that carries none. */
  readonly at: string | null;
  readonly what: string;
  readonly more: readonly string[];
}

/** A log line's date and time, to the minute or the second. */
const STAMP = /^\d{4}-\d{2}-\d{2}[ T]\d{2}:\d{2}(?::\d{2})?/;
/** The zone after a time: its offset from UTC in brackets, or Z. */
const ZONE = /^(?:\s\(UTC[+-]\d{2}:\d{2}\)|Z)/;
/** The dash or dot between a line's time and what happened, with the spaces before it and one after. */
const TIME_MARK = /^\s+[·—–-]\s/;
const SEPARATOR = " · ";
const BULLET = /^[-*]\s+/;

/** A timed line's time and what it says, a bullet before the time allowed; null for a line without a time. */
const timedOf = (line: string): { readonly at: string; readonly said: string } | null => {
  const body = line.replace(BULLET, "");
  const stamp = STAMP.exec(body)?.[0];
  if (stamp === undefined) return null;
  const zone = ZONE.exec(body.slice(stamp.length))?.[0] ?? "";
  const at = `${stamp}${zone}`;
  const mark = TIME_MARK.exec(body.slice(at.length))?.[0];
  if (mark === undefined) return null;
  const said = lineRest(body.slice(at.length + mark.length));
  return said === null ? null : { at, said };
};

/** A shift log's lines as its moments, oldest first as written. A line without a time stays with the moment above it. */
export const logEntries = (lines: readonly string[]): readonly LogEntry[] => {
  const entries: { at: string | null; what: string; more: string[] }[] = [];
  for (const raw of lines) {
    const line = raw.trim();
    if (line === "" || line.startsWith("#")) continue;
    const timed = timedOf(line);
    if (timed !== null) {
      const [what = "", ...more] = timed.said.split(SEPARATOR);
      entries.push({ at: timed.at, what, more });
      continue;
    }
    const last = entries.at(-1);
    if (last === undefined || raw.trimStart() === raw) entries.push({ at: null, what: line.replace(BULLET, ""), more: [] });
    else last.more.push(line.replace(BULLET, ""));
  }
  return entries;
};

/** A shift log as a timeline: one moment a line, its time first, never the log's own text in a block. It is drawn again only when it has other lines. */
export const ShiftLogView = memo(function ShiftLogView({ lines }: Readonly<{ lines: readonly string[] }>) {
  const { t } = useTranslation(NAMESPACES.shifts);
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
      {withKeys(entries, (entry) => `${entry.at ?? ""} ${entry.what}`).map(({ key, item: entry }) => (
        <Timeline.Item key={key} data-testid="log-entry" title={<Text size="sm" fw={500} style={{ overflowWrap: "anywhere" }}><InlineText text={entry.what} /></Text>}>
          {withKeys(entry.more, (part) => part).map(({ key: partKey, item: part }) => (
            <Text key={partKey} size="sm" c="dimmed" style={{ overflowWrap: "anywhere" }}>
              <InlineText text={part} />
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
});
