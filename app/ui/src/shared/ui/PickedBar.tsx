import { Button, Group, Text } from "@mantine/core";
import type { ReactNode } from "react";
import { HeldInView } from "./HeldInView";
import { OnPage } from "./OnPage";

/** What can be done with the rows chosen in a list together: it follows the list and stays in view, so a row chosen anywhere in it has its buttons at hand and none moves. */
export const PickedBar = ({ count, clear, onClear, children }: Readonly<{ /** How many are chosen, in words. */ count: string; clear: string; onClear: () => void; children: ReactNode }>) => (
  <HeldInView>
    <OnPage>
      <Group gap="xs" data-testid="picked">
        <Text size="sm" role="status">{count}</Text>
        <Button size="compact-sm" variant="subtle" onClick={onClear}>
          {clear}
        </Button>
        {children}
      </Group>
    </OnPage>
  </HeldInView>
);
