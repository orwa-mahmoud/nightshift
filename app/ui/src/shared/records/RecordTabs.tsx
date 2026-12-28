import { IconAlertTriangle } from "@tabler/icons-react";
import { UnstyledButton } from "@mantine/core";
import { type ReactNode, useEffect, useRef } from "react";
import classes from "./record-tabs.module.css";

export interface RecordTab<V extends string> {
  readonly value: V;
  readonly label: string;
  readonly icon: ReactNode;
  /** How many things it holds, where a number says something. */
  readonly count?: number | undefined;
  /** Nothing is in it: it stays in its place, greyed, and opens on the reason. */
  readonly empty: boolean;
  /** Something that should be in it is not there. */
  readonly warns?: boolean;
}

interface Props<V extends string> {
  readonly label: string;
  readonly tabs: readonly RecordTab<V>[];
  readonly value: V;
  readonly onChange: (value: V) => void;
}

/** The parts of an open record, always the same ones in the same place. They are plain buttons, so the arrow keys stay with the records on either side. */
export const RecordTabs = <V extends string>({ label, tabs, value, onChange }: Readonly<Props<V>>) => {
  const row = useRef<HTMLElement>(null);
  useEffect(() => { row.current?.querySelector("[aria-current]")?.scrollIntoView({ block: "nearest", inline: "center" }); }, [value]);
  return (
    <nav ref={row} className={classes.row} aria-label={label}>
      {tabs.map((tab) => (
        <UnstyledButton key={tab.value} className={classes.tab} data-tab={tab.value} data-empty={tab.empty && tab.warns !== true} aria-current={tab.value === value ? "true" : undefined} onClick={() => { onChange(tab.value); }}>
          {tab.warns === true ? <IconAlertTriangle size={16} color="var(--mantine-color-orange-6)" aria-hidden /> : tab.icon}
          {tab.label}
          {tab.count !== undefined && tab.count > 0 && <span className={classes.count}>{tab.count}</span>}
        </UnstyledButton>
      ))}
    </nav>
  );
};
