import { Anchor, Group, Text } from "@mantine/core";
import type { ReactNode } from "react";
import { Link } from "react-router";

/** The size of the icon that opens a line. */
export const LINE_ICON = 14;

/** One thing a card or a table row says is going on: an icon, then what it is, cut at its end when it does not fit, then a `count`, which is never cut. With `to`, a link whose press stays its own; without, a press opens what the row or card is about, as anywhere on it. */
export const IconLine = ({ icon, to, strong = false, count, wraps = false, children }: Readonly<{ /** Goes on over new lines instead of being cut; for one that is no link. */ wraps?: boolean; /** Drawn at `LINE_ICON`. */ icon: ReactNode; to?: string; strong?: boolean; count?: string; children: ReactNode }>) => (
  <Group gap={6} wrap="nowrap" {...(wraps ? { align: "flex-start" } : {})} {...(strong ? {} : { c: "dimmed" })}>
    {icon}
    {to === undefined ? (
      <Text component="div" size="xs" fw={strong ? 600 : 400} style={wraps ? { overflowWrap: "anywhere" } : { display: "flex", minWidth: 0 }}>
        <Text span inherit truncate={!wraps}>{children}</Text>
        {count !== undefined && wraps && " · "}
        {count !== undefined && <Text span inherit style={{ flex: "none", whiteSpace: "pre" }}>{wraps ? count : ` · ${count}`}</Text>}
      </Text>
    ) : (
      <Anchor component={Link} to={to} size="xs" c="inherit" fw={strong ? 600 : 400} truncate onClick={(event) => { event.stopPropagation(); }}>
        {children}
      </Anchor>
    )}
  </Group>
);
