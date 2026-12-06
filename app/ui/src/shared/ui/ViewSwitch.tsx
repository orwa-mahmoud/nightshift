import { Group, SegmentedControl } from "@mantine/core";
import type { ReactNode } from "react";
import classes from "./view-switch.module.css";

export interface ViewOption<V extends string> {
  readonly value: V;
  readonly label: string;
  readonly icon?: ReactNode;
}

/** One view of a page at a time: a glass switch between its views, each with its icon. */
export const ViewSwitch = <V extends string>({ label, value, options, onChange }: Readonly<{ label: string; value: V; options: readonly ViewOption<V>[]; onChange: (value: V) => void }>) => (
  <SegmentedControl
    classNames={{ root: classes.root, indicator: classes.indicator, label: classes.label, control: classes.control }}
    style={{ alignSelf: "flex-start" }}
    aria-label={label}
    value={value}
    onChange={(chosen) => {
      const option = options.find((candidate) => candidate.value === chosen);
      if (option !== undefined) onChange(option.value);
    }}
    data={options.map((option) => ({
      value: option.value,
      label:
        option.icon === undefined ? (
          option.label
        ) : (
          <Group gap={6} wrap="nowrap" justify="center">
            {option.icon}
            {option.label}
          </Group>
        ),
    }))}
  />
);
