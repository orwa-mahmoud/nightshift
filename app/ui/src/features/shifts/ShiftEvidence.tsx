import { DESTINATION_KINDS } from "@contracts/delegation";
import type { ShiftDetail } from "@contracts/shifts";
import { Anchor, Stack, Text } from "@mantine/core";
import { GUIDE_TARGET_ATTRIBUTE, guideTarget } from "@shared/delegation/guidance";
import { InlineText } from "@shared/markdown/InlineText";
import { entriesOfParts, type EvidenceEntry } from "@shared/records/evidence-entries";
import { EvidenceGallery } from "@shared/records/EvidenceGallery";
import { EvidenceViewer } from "@shared/records/EvidenceViewer";
import { MARKDOWN_FILE } from "@shared/records/paths";
import { useReceiptLabel } from "@shared/records/receipt-label";
import { formOf, sortedEvidence } from "@shared/records/receipt-parts";
import { RecordFileLink } from "@shared/records/RecordFileLink";
import { PathText } from "@shared/ui/PathText";
import { Section } from "@shared/ui/Section";
import { useMemo, useState } from "react";
import { type EvidenceGroup, evidenceGroups, type EvidenceItem } from "./shift-evidence";

interface ShownGroup extends EvidenceGroup {
  readonly title: string;
  /** What the viewer can show, a before and after as one. */
  readonly entries: readonly EvidenceEntry[];
  /** The files the app does not draw. */
  readonly others: readonly EvidenceItem[];
}

/** A group's pictures and clips as the viewer steps through them, and its other files. */
const shownOf = (group: EvidenceGroup, title: string): ShownGroup => {
  const kept = group.files.flatMap(({ name, inReceipts }) => (inReceipts === null ? [] : [{ form: formOf(inReceipts), label: name, path: inReceipts }]));
  const sorted = sortedEvidence(kept);
  const undrawn = new Set(sorted.files.map((file) => file.path));
  return {
    ...group,
    title,
    entries: entriesOfParts(sorted, { item: title, receiptId: group.key }),
    others: group.files.filter((file) => file.inReceipts === null || undrawn.has(file.inReceipts)),
  };
};

/** A file the app does not draw: its name, which opens a page of text in a window. */
const OtherFile = ({ projectId, file }: Readonly<{ projectId: string; file: EvidenceItem }>) => {
  const name = <PathText path={file.name} size="sm" />;
  return (
    <div data-testid="evidence-other" {...{ [GUIDE_TARGET_ATTRIBUTE]: guideTarget(DESTINATION_KINDS.evidence, file.id) }}>
      {MARKDOWN_FILE.test(file.name) ? <RecordFileLink projectId={projectId} path={file.path}>{name}</RecordFileLink> : name}
    </div>
  );
};

const NO_ENTRIES: readonly EvidenceEntry[] = [];

/** What a group's evidence belongs to: an item, which a press opens, or a page of the shift. */
const GroupTitle = ({ title, itemId, onOpenItem }: Readonly<{ title: string; itemId: string | null; onOpenItem: (itemId: string) => void }>) =>
  itemId === null ? <InlineText text={title} /> : (
    <Anchor component="button" type="button" inherit ta="start" onClick={() => { onOpenItem(itemId); }}>
      <InlineText text={title} />
    </Anchor>
  );

/** All the evidence of a shift and nothing else, under the item each piece belongs to. A picture, a before and after, or a clip opens filling the screen, and steps on through that item's; the item's name opens its own window on its evidence. */
export const ShiftEvidence = ({ projectId, shift, onOpenItem }: Readonly<{ projectId: string; shift: ShiftDetail; onOpenItem: (itemId: string) => void }>) => {
  const labelOf = useReceiptLabel();
  const [opened, setOpened] = useState<{ readonly group: string; readonly index: number } | null>(null);
  const groups = useMemo(
    () => evidenceGroups(shift).map((group) => shownOf(group, group.receipt === null ? "" : labelOf(shift, group.receipt))),
    [shift, labelOf],
  );
  const targets = useMemo(
    () => new Map(groups.flatMap(({ files }) => files.map((file) => [file.inReceipts ?? file.path, guideTarget(DESTINATION_KINDS.evidence, file.id)]))),
    [groups],
  );
  return (
    <Section>
      <Stack gap="xl">
        {groups.map((group) => (
          <Stack key={group.key} gap="sm" component="section" data-testid="evidence-group">
            {group.title !== "" && (
              <Text component="h3" fw={600} m={0}>
                <GroupTitle title={group.title} itemId={group.receipt?.itemId ?? null} onOpenItem={onOpenItem} />
              </Text>
            )}
            <EvidenceGallery
              projectId={projectId}
              shiftId={shift.id}
              entries={group.entries}
              targetOf={(path) => targets.get(path)}
              onOpen={(entry) => { setOpened({ group: group.key, index: group.entries.indexOf(entry) }); }}
            />
            {group.others.map((file) => <OtherFile key={file.id} projectId={projectId} file={file} />)}
          </Stack>
        ))}
      </Stack>
      <EvidenceViewer projectId={projectId} shiftId={shift.id} entries={groups.find(({ key }) => key === opened?.group)?.entries ?? NO_ENTRIES} openIndex={opened?.index ?? null} onOpen={(index) => { setOpened((was) => (was === null || index === null ? null : { ...was, index })); }} />
    </Section>
  );
};
