import { PLAN_PLACES } from "@contracts/plans";
import { Group, Text } from "@mantine/core";
import { AssignmentSummary } from "./AssignmentRow";
import { useListInHand } from "./context";
import { type LineRef, saidAt } from "./lines";
import { useAgentWords } from "./use-words";

/** What a place says when its item is silent: the list's line for it. */
const useSaid = () => {
  const { plan } = useListInHand();
  return (line: LineRef) => saidAt(plan, line) ?? ("item" in line && (line.place === PLAN_PLACES.reviewer || line.place === PLAN_PLACES.builder || line.place === PLAN_PLACES.fallback) ? saidAt(plan, { ...line, item: null }) : null);
};

/** Several agents one after another, each under its role once there is more than one. */
export const Agents = ({ lines, bare = false }: Readonly<{ lines: readonly LineRef[]; /** Their roles need no words where the line's own name says them. */ bare?: boolean }>) => {
  const { projectId } = useListInHand();
  const words = useAgentWords(projectId);
  const said = useSaid();
  return lines.map((line) => (
    <Group key={JSON.stringify(line)} gap={6} align="flex-start" data-place={line.place}>
      {!bare && lines.length > 1 && <Text size="xs" c="dimmed">{words.role(line, true)}:</Text>}
      <AssignmentSummary line={line} said={said(line)} />
    </Group>
  ));
};

/** What stands beside the agents of a line: how they agree, how long they go on, where they come from. */
export const Beside = ({ children }: Readonly<{ children: string }>) => <Text size="xs" c="dimmed">{children}</Text>;
