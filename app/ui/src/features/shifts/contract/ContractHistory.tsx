import type { ContractChange } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { Blocks, PROSE } from "@shared/markdown/Blocks";
import { InlineText } from "@shared/markdown/InlineText";
import { parseBlocks } from "@shared/markdown/parse";
import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { useChangedBy } from "../use-changed-by";
import { changedParts } from "./changed-parts";
import classes from "./contract-history.module.css";

/** One side of a change: the text as it was, or as it became. */
const Side = ({ label, text }: Readonly<{ label: string; text: string }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const blocks = useMemo(() => parseBlocks(text), [text]);
  return (
    <div className={classes.side}>
      <Text size="xs" c="dimmed">{label}</Text>
      <Text component="div" size="sm" dir="auto" className={classes.text}>
        {blocks.length === 0 ? <Text span size="sm" c="dimmed">{t("terms.nothing")}</Text> : <Blocks blocks={blocks} context={PROSE} />}
      </Text>
    </div>
  );
};

/** One change: when and by whom, then each part it touched as it was and as it became. */
const Change = ({ change }: Readonly<{ change: ContractChange }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const changedBy = useChangedBy();
  const parts = useMemo(() => changedParts(change.before, change.after), [change.before, change.after]);
  return (
    <li className={classes.change} data-testid="contract-change">
      <Text size="sm" fw={500}>{`${format.dateTime(change.at)} · ${changedBy(change.by)}`}</Text>
      {parts.length === 0 && <Text size="sm" c="dimmed">{t("terms.reordered")}</Text>}
      {parts.map(({ heading, before, after }) => (
        <Stack key={heading ?? ""} gap={4}>
          {heading !== null && <Text size="sm" style={{ overflowWrap: "anywhere" }}><InlineText text={heading} /></Text>}
          <div className={classes.sides}>
            <Side label={t("terms.before")} text={before} />
            <Side label={t("terms.after")} text={after} />
          </div>
        </Stack>
      ))}
    </li>
  );
};

/** Every change of a shift's contract, or of its gates, the newest first, with the old and the new text side by side. */
export const ContractHistory = ({ changes }: Readonly<{ /** Null for a shift that began before they were kept. */ changes: readonly ContractChange[] | null }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  if (changes === null || changes.length === 0) return <Text size="sm" c="dimmed">{t(changes === null ? "terms.unkept" : "terms.never")}</Text>;
  return (
    <ol className={classes.changes}>
      {changes.map((change) => <Change key={`${change.at} ${change.after}`} change={change} />)}
    </ol>
  );
};
