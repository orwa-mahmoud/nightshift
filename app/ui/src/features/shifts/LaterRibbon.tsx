import type { ShiftItem } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { useTranslation } from "react-i18next";
import classes from "./later-ribbon.module.css";

/** A ribbon folded over the edge of an item's card: it was added after the shift started, or changed since. Nothing for one that stands as it was planned. */
export const LaterRibbon = ({ item }: Readonly<{ item: ShiftItem }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const kind = laterKind(item);
  return kind === null ? null : <span className={classes.ribbon} data-kind={kind} data-testid="later-ribbon">{t(`later.${kind}`)}</span>;
};

/** How an item differs from the list the shift started with. */
export const laterKind = ({ addedLater = false, changedLater = false }: ShiftItem): "added" | "changed" | null => {
  if (addedLater) return "added";
  return changedLater ? "changed" : null;
};
