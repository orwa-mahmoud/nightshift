import { Stack, Text } from "@mantine/core";
import { useClicksOn } from "@shared/catalog/use-clicks-on";
import { FINDING_ACTIONS } from "./actions";
import { findingKey, type ProjectFinding } from "./api";
import { FindingButtons } from "./FindingCard";

/** What a person does with one open finding, on any page, and why keeping it did not work. `onClose` asks what became of it. */
export const FindingDeeds = ({ finding, onClose, onKept }: Readonly<{ finding: ProjectFinding; onClose: () => void; onKept?: () => void }>) => {
  const { click, of } = useClicksOn("findings");
  const id = findingKey(finding);
  const { busy, error } = of(id);
  const keep = () => {
    // Once it is kept it leaves the list, and this card with it, so the page hears of it either way.
    void click(id, FINDING_ACTIONS.keep, { projectId: finding.projectId, findingId: finding.id }).then((ran) => { if (ran) onKept?.(); });
  };
  return (
    <Stack gap={4}>
      <FindingButtons keeping={busy !== null} onClose={onClose} onKeep={keep} />
      {error !== null && <Text size="xs" c="red" role="alert">{error}</Text>}
    </Stack>
  );
};
