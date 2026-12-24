import { Anchor, Group, Text } from "@mantine/core";
import type { ReactNode } from "react";
import { Link } from "react-router";

/** The size of the icon that opens a line. */
export const LINE_ICON = 14;

/** One thing a card or a table row says is going on: an icon, then what it is, cut at its end when it does not fit, then a `count`, which is never cut. With `to`, a link whose press stays its own; without, a press opens what the row or card is about, as anywhere on it. */
export const IconLine = ({ icon, to, strong = false, count, children }: Readonly<{ /** Drawn at `LINE_ICON`. */ icon: ReactNode; to?: string; strong?: boolean; count?: string; children: ReactNode }>) => (
  <Group gap={6} wrap="nowrap" {...(strong ? {} : { c: "dimmed" })}>
    {icon}
    {to === undefined ? (
      <Text component="div" size="xs" fw={strong ? 600 : 400} style={{ display: "flex", minWidth: 0 }}>
        <Text span inherit truncate>{children}</Text>
        {count !== undefined && <Text span inherit style={{ flex: "none", whiteSpace: "pre" }}>{` · ${count}`}</Text>}
      </Text>
    ) : (
      <Anchor component={Link} to={to} size="xs" c="inherit" fw={strong ? 600 : 400} truncate onClick={(event) => { event.stopPropagation(); }}>
        {children}
      </Anchor>
    )}
  </Group>
);
