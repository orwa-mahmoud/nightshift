import type { StorageParts } from "@contracts/health";
import { Progress } from "@mantine/core";

/** The parts of the room a project's Nightshift folder takes, what can go first, each with its colour in the bar. */
export const PARTS = ["build", "worktrees", "logs", "records"] as const satisfies readonly (keyof StorageParts)[];
export const PART_COLOURS = { build: "yellow", worktrees: "blue", logs: "grape", records: "teal" } as const satisfies Record<keyof StorageParts, string>;

const WHOLE = 100;

/** How the room is shared between its parts. What stands beside it says it in words. */
export const StorageBar = ({ parts }: Readonly<{ parts: StorageParts }>) => {
  const bytes = PARTS.reduce((sum, part) => sum + parts[part], 0);
  return (
    <Progress.Root size="lg" radius="xl" aria-hidden>
      {PARTS.map((part) => <Progress.Section key={part} value={bytes === 0 ? 0 : (parts[part] / bytes) * WHOLE} color={PART_COLOURS[part]} />)}
    </Progress.Root>
  );
};
