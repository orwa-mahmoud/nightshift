import { Badge } from "@mantine/core";
import type { ReactNode } from "react";

/** Which side of a before and after a picture is. */
export const EvidenceSide = ({ after, children }: Readonly<{ after: boolean; children: ReactNode }>) => (
  <Badge component="span" size="lg" variant="light" color={after ? "teal" : "gray"} style={{ alignSelf: "flex-start", flex: "none" }}>
    {children}
  </Badge>
);
