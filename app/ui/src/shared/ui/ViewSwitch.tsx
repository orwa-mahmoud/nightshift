import { classNames } from "@core/class-names";
import { Group, SegmentedControl, Tooltip, VisuallyHidden } from "@mantine/core";
import { useFormat } from "@shared/format";
import { type ReactNode, useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import classes from "./view-switch.module.css";

export interface ViewOption<V extends string> {
  readonly value: V;
  readonly label: string;
  readonly icon?: ReactNode;
  /** How many in it wait for the person; it shows also where the name is put away, and nothing shows for none. */
  readonly open?: number | undefined;
}

interface Props<V extends string> {
  readonly label: string;
  readonly value: V;
  readonly options: readonly ViewOption<V>[];
  readonly onChange: (value: V) => void;
  /** Flat, for inside a bar: only the open view shows its name, the others their icon. */
  readonly inBar?: boolean;
  /** Each view as its icon alone, named on hover and to a screen reader. */
  readonly iconsOnly?: boolean;
}

/** How many wait in a view, on its icon or beside its name. */
const OpenCount = ({ count }: Readonly<{ count: number | undefined }>) => {
  const { t } = useTranslation();
  const format = useFormat();
  if (count === undefined || count === 0) return null;
  return (
    <span className={classes.open} data-testid="open-count">
      <span aria-hidden>{format.number(count)}</span>
      <VisuallyHidden>{` ${t("openCount", { count })}`}</VisuallyHidden>
    </span>
  );
};

/** A view's icon and name; with its name put away, the icon alone, named on hover and to a screen reader. */
const optionLabel = <V extends string>(option: ViewOption<V>, iconsOnly: boolean, away: boolean): ReactNode => {
  if (option.icon === undefined) return option.label;
  if (iconsOnly) {
    return (
      <Tooltip label={option.label}>
        <Group gap={0} justify="center" aria-label={option.label}>
          {option.icon}
        </Group>
      </Tooltip>
    );
  }
  return (
    <Tooltip label={option.label} disabled={!away}>
      <Group gap={0} wrap="nowrap" justify="center">
        {option.icon}
        <span className={classNames(classes.name, away ? classes.away : undefined)}>
          {option.label}
        </span>
        <OpenCount count={option.open} />
      </Group>
    </Tooltip>
  );
};

/** The nearest row around `element` that scrolls sideways. */
const rowAround = (element: HTMLElement | null): HTMLElement | null => {
  for (let row = element?.parentElement ?? null; row !== null; row = row.parentElement) if (["auto", "scroll"].includes(getComputedStyle(row).overflowX)) return row;
  return null;
};

/** One view of a page at a time: a switch between its views, each with its icon. */
export const ViewSwitch = <V extends string>({ label, value, options, onChange, inBar = false, iconsOnly = false }: Readonly<Props<V>>) => {
  const root = useRef<HTMLDivElement>(null);
  // Where there is no room for every view, the chosen one is brought into sight: only the row around the views scrolls, never the page. A switch of icons is a tool beside them, and pulls nothing.
  useEffect(() => {
    const row = rowAround(root.current);
    const chosen = root.current?.querySelector("[data-active]");
    if (iconsOnly || row === null || !chosen) return;
    const [all, one] = [row.getBoundingClientRect(), chosen.getBoundingClientRect()];
    row.scrollLeft += one.left + one.width / 2 - (all.left + all.width / 2);
  }, [iconsOnly, value]);
  const views = (
    <SegmentedControl
      ref={root}
      classNames={{
        root: classNames(classes.root, inBar ? classes.bar : classes.plain),
        indicator: classes.indicator,
        label: classNames(classes.label, iconsOnly ? classes.icon : undefined),
        control: classes.control,
      }}
      style={inBar ? { alignSelf: "center" } : undefined}
      aria-label={label}
      value={value}
      onChange={(chosen) => {
        const option = options.find((candidate) => candidate.value === chosen);
        if (option !== undefined) onChange(option.value);
      }}
      data={options.map((option) => ({ value: option.value, label: optionLabel(option, iconsOnly, inBar && option.value !== value) }))}
    />
  );
  return inBar ? views : <div className={classes.glass}>{views}</div>;
};
