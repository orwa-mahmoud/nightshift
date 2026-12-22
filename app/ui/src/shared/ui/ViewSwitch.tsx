import { classNames } from "@core/class-names";
import { Group, SegmentedControl, Tooltip } from "@mantine/core";
import { type ReactNode, useEffect, useRef } from "react";
import { NAME_AWAY, useIsBarTight } from "./tight-bar";
import classes from "./view-switch.module.css";

export interface ViewOption<V extends string> {
  readonly value: V;
  readonly label: string;
  readonly icon?: ReactNode;
}

interface Props<V extends string> {
  readonly label: string;
  readonly value: V;
  readonly options: readonly ViewOption<V>[];
  readonly onChange: (value: V) => void;
  /** Flat, for inside the page bar, rather than a glass switch of its own. */
  readonly inBar?: boolean;
  /** Each view as its icon alone, named on hover and to a screen reader. */
  readonly iconsOnly?: boolean;
}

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
        <span className={classNames(classes.name, away ? classes.away : undefined)} {...(away ? { [NAME_AWAY]: "" } : {})}>
          {option.label}
        </span>
      </Group>
    </Tooltip>
  );
};

/** One view of a page at a time: a switch between its views, each with its icon. */
export const ViewSwitch = <V extends string>({ label, value, options, onChange, inBar = false, iconsOnly = false }: Readonly<Props<V>>) => {
  const root = useRef<HTMLDivElement>(null);
  const tight = useIsBarTight() && inBar;
  // In a bar too narrow for every view, the chosen one is brought into sight. A switch of icons is a tool beside them, and pulls nothing.
  useEffect(() => {
    if (inBar && !iconsOnly) root.current?.querySelector("[data-active]")?.scrollIntoView({ block: "nearest", inline: "center" });
  }, [inBar, iconsOnly, value]);
  return (
    <SegmentedControl
      ref={root}
      classNames={{
        root: classNames(classes.root, inBar ? classes.bar : classes.glass),
        indicator: classes.indicator,
        label: classNames(classes.label, iconsOnly ? classes.icon : undefined),
        control: classes.control,
      }}
      style={{ alignSelf: inBar ? "center" : "flex-start" }}
      aria-label={label}
      value={value}
      onChange={(chosen) => {
        const option = options.find((candidate) => candidate.value === chosen);
        if (option !== undefined) onChange(option.value);
      }}
      data={options.map((option) => ({ value: option.value, label: optionLabel(option, iconsOnly, tight && option.value !== value) }))}
    />
  );
};
