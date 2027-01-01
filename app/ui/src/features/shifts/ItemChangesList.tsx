import { type ChangedItemPart, ITEM_OWN_PARTS, ITEM_SECTIONS, type ItemChange } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { QueryState } from "@shared/ui/QueryState";
import { Fragment, useMemo } from "react";
import { useTranslation } from "react-i18next";
import { useItemChanges } from "./api";
import classes from "./item-changes-list.module.css";
import { useChangedBy } from "./use-changed-by";
import { RUNS, wordsDiff } from "./words-diff";

/** What a part of an item is called, as the list of its sections names it. */
export const useItemPartTitle = () => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { t: tPlans } = useTranslation(NAMESPACES.plans);
  return ({ part, name }: Pick<ChangedItemPart, "part" | "name">): string => {
    switch (part) {
      case ITEM_SECTIONS.own: return name ?? "";
      case ITEM_SECTIONS.setup: return t("itemView.setup");
      case ITEM_OWN_PARTS.done: return t("itemView.done");
      case ITEM_OWN_PARTS.who: return t("itemView.who");
      default: return tPlans(`edit.${part}`);
    }
  };
};

/** The old and the new text of a part together. */
const Together = ({ before, after }: Pick<ChangedItemPart, "before" | "after">) => {
  const runs = useMemo(() => wordsDiff(before, after), [before, after]);
  return (
    <Text component="div" size="sm" dir="auto" className={classes.text}>
      {runs.map(({ kind, text }, index) => {
        const key = `${String(index)} ${kind}`;
        if (kind === RUNS.same) return <Fragment key={key}>{text}</Fragment>;
        return kind === RUNS.added ? <ins key={key} className={classes.added}>{text}</ins> : <del key={key} className={classes.removed}>{text}</del>;
      })}
    </Text>
  );
};

/** One change: when and by whom, where it moved the item, and each part it touched. */
const Change = ({ change: { by, at, places, isSameText, parts } }: Readonly<{ change: ItemChange }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const changedBy = useChangedBy();
  const titleOf = useItemPartTitle();
  const isKept = by !== null && at !== null;
  return (
    <li className={classes.change} data-testid="item-change">
      <Text size="sm" fw={500}>{isKept ? `${format.dateTime(at)} · ${changedBy(by)}` : t("itemChanges.unkept")}</Text>
      {!isKept && <Text size="sm" c="dimmed">{t(isSameText ? "itemChanges.unkeptSame" : "itemChanges.unkeptAbout")}</Text>}
      {places !== null && <Text size="sm">{t("itemChanges.moved", places)}</Text>}
      {!isSameText && parts.length === 0 && <Text size="sm" c="dimmed">{t("itemChanges.reordered")}</Text>}
      {parts.map(({ part, name, before, after }) => (
        <Stack key={`${part} ${name ?? ""}`} gap={2}>
          <Text size="xs" c="dimmed">{titleOf({ part, name })}</Text>
          <Together before={before} after={after} />
        </Stack>
      ))}
    </li>
  );
};

/** Every change of an item since the shift began, the newest first. */
export const ItemChangesList = ({ projectId, shiftId, itemId }: Readonly<{ projectId: string; shiftId: string; itemId: string }>) => {
  const read = useItemChanges(projectId, shiftId, itemId);
  const changes = read.data?.changes ?? [];
  return (
    <QueryState isPending={read.isPending} error={read.error} hasData={read.data !== undefined} onRetry={() => void read.refetch()}>
      <ol className={classes.changes}>
        {changes.map((change, index) => <Change key={changes.length - index} change={change} />)}
      </ol>
    </QueryState>
  );
};
