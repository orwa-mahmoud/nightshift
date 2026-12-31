import { scaledText, TYPE_SCALE } from "@core/theme";
import { Group, Paper, Text } from "@mantine/core";
import { classNames } from "@core/class-names";
import type { ReactNode } from "react";
import page from "./page.module.css";
import surfaces from "./surfaces.module.css";

/** One figure at a glance: what it counts, the figure, and a quiet line on what it means. */
export const StatTile = ({ icon, label, value, note, ...data }: Readonly<{ icon: ReactNode; label: string; value: ReactNode; note?: ReactNode } & Record<`data-${string}`, string>>) => (
  <Paper className={classNames(page.tile, surfaces.glass)} {...data}>
    <Group gap={6} c="dimmed" wrap="nowrap">
      {icon}
      <Text size="xs" tt="uppercase" fw={500} style={{ letterSpacing: "0.06em" }}>
        {label}
      </Text>
    </Group>
    {/* A long figure gets smaller before it breaks over two lines. */}
    <Text fz={`min(${scaledText(TYPE_SCALE.figure)}, 12.5cqi)`} fw={600} mt={4} style={{ letterSpacing: "-0.02em" }}>
      {value}
    </Text>
    {note !== undefined && (
      <Text size="xs" c="dimmed">
        {note}
      </Text>
    )}
  </Paper>
);

/** A row of stat tiles that wraps on a narrow screen. */
export const StatTiles = ({ children }: Readonly<{ children: ReactNode }>) => <div className={page.tiles}>{children}</div>;
