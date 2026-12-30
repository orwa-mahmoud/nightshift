import { NAMESPACES } from "@core/constants";
import { Code, Stack, Text } from "@mantine/core";
import { isRecord } from "@shared/catalog/arguments";
import { withKeys } from "@shared/ui/keys";
import { Fragment } from "react";
import { useTranslation } from "react-i18next";
import { type DiffLine, editsOf } from "./tool-call";

const DIFF_COLOURS = { "+": "var(--mantine-color-teal-light)", "-": "var(--mantine-color-red-light)", " ": "transparent" } as const;

/** The longest value that stands on the line of its name. */
const ON_ONE_LINE = 60;

/** A call's fields; none for an input that has no names. */
export const fieldsOf = (input: unknown): Readonly<Record<string, unknown>> | null =>
  isRecord(input) ? { ...input } : null;

/** The folder a command runs in, as the agents name it. */
const FOLDER_FIELD = "cwd";

/** A field's name in words: `run_in_background` and `runInBackground` both read as "run in background". */
const spokenField = (name: string): string => name.replace(/([a-z])([A-Z])/g, "$1 $2").replaceAll("_", " ").toLowerCase();

const valueText = (value: unknown): string => {
  if (typeof value === "string") return value;
  return typeof value === "object" && value !== null ? JSON.stringify(value, null, 2) : String(value);
};

/** What a call was given, field by field: each by its name, and a text as it is written, with its own line breaks. */
export const CallFields = ({ input, maxHeight }: Readonly<{ input: unknown; maxHeight: number }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const block = (text: string) => (
    <Code block dir="ltr" style={{ maxHeight, overflow: "auto", whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>
      {text}
    </Code>
  );
  const fields = fieldsOf(input);
  if (fields === null) return block(valueText(input));
  return (
    <Stack gap={4} data-testid="call-fields">
      {Object.entries(fields).map(([name, value]) => {
        const text = valueText(value);
        return (
          <Text key={name} component="div" size="xs" style={{ overflowWrap: "anywhere" }}>
            <Text span inherit c="dimmed">
              {name === FOLDER_FIELD ? t("ask.runsIn") : <bdi>{spokenField(name)}</bdi>}
            </Text>{" "}
            {text.length > ON_ONE_LINE || text.includes("\n") ? block(text) : <Code dir="ltr">{text}</Code>}
          </Text>
        );
      })}
    </Stack>
  );
};

const Lines = ({ lines, maxHeight }: Readonly<{ lines: readonly DiffLine[]; maxHeight: number }>) => (
  <Code block dir="ltr" p={0} style={{ maxHeight, overflow: "auto" }} data-testid="tool-diff">
    {withKeys(lines, (line) => `${line.sign}${line.text}`).map(({ key, item: line }) => (
      <div key={key} data-sign={line.sign} style={{ background: DIFF_COLOURS[line.sign], whiteSpace: "pre-wrap", overflowWrap: "anywhere", paddingInline: 8 }}>
        {line.sign} {line.text}
      </div>
    ))}
  </Code>
);

/** An edit as the lines it takes out and puts in, under each file it changes; one that says neither, by its fields. */
export const EditLines = ({ input, maxHeight }: Readonly<{ input: unknown; maxHeight: number }>) => {
  const edits = editsOf(input);
  if (edits.every(({ lines }) => lines.length === 0)) return <CallFields input={input} maxHeight={maxHeight} />;
  return withKeys(edits, ({ file }) => file).map(({ key, item: { file, lines } }) => (
    <Fragment key={key}>
      {file !== "" && <Code dir="ltr" style={{ overflowWrap: "anywhere" }}>{file}</Code>}
      {lines.length > 0 && <Lines lines={lines} maxHeight={maxHeight} />}
    </Fragment>
  ));
};
