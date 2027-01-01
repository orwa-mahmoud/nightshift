import type { ControlProcess } from "@contracts/control-room";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Group, Stack, Text, Tooltip } from "@mantine/core";
import { Folded } from "@shared/ui/Folded";
import { IconPower } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { countBelow } from "./agent-words";
import { useIsAlerted } from "./alerts/alerted";
import classes from "./crew.module.css";
import type { StopTarget } from "./use-stopping";
import { useLiveWords } from "./words";

/** A list of processes shows this many before the rest wait behind a click. */
const ROWS = 8;

interface Props {
  readonly processes: readonly ControlProcess[];
  readonly onStop: (target: StopTarget) => void;
  /** The process being stopped now. */
  readonly busy: number | null;
  /** What is said under a process beside its number. */
  readonly noteOf?: (process: ControlProcess) => string | null;
}

/** Processes one under another, the largest first, each with its figures and its Stop. */
export const ProcessList = ({ processes, onStop, busy, noteOf }: Props) => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const { say } = useLiveWords();
  const isAlerted = useIsAlerted();
  // What the person came for is not left behind the fold.
  const shown = [...processes].sort((one, other) => Number(isAlerted(other.pid)) - Number(isAlerted(one.pid)));
  return (
    <Stack gap={6} data-testid="processes">
      <Folded items={shown} rows={ROWS}>
        {(process) => (
          <Group key={process.pid} className={classes.process} data-alerted={isAlerted(process.pid) || undefined} gap="xs" wrap="nowrap" justify="space-between">
            <Stack gap={0} miw={0} style={{ overflowWrap: "anywhere" }}>
              <Text size="sm" dir="auto">{process.name}</Text>
              <Text size="xs" c="dimmed">{[t("processNumber", { pid: String(process.pid) }), noteOf?.(process)].filter(Boolean).join(" · ")}</Text>
            </Stack>
            <Group gap="xs" wrap="nowrap" style={{ flexShrink: 0 }}>
              <Text size="xs" style={{ fontVariantNumeric: "tabular-nums", whiteSpace: "nowrap" }}>{`${say("memory", process.memory)} · ${say("processor", process.processor)}`}</Text>
              <Tooltip label={t("stop.process")}>
                <ActionIcon size={26} variant="subtle" color="red" loading={busy === process.pid} aria-label={t("stop.processOf", { name: process.name })} onClick={() => { onStop({ process, below: countBelow(processes, process.pid) }); }}>
                  <IconPower size={16} />
                </ActionIcon>
              </Tooltip>
            </Group>
          </Group>
        )}
      </Folded>
    </Stack>
  );
};
