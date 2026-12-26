import { NAMESPACES } from "@core/constants";
import { Alert, Badge, Code, Group, SimpleGrid, Stack, Table, Text, UnstyledButton } from "@mantine/core";
import { useFormat } from "@shared/format";
import { SortHead } from "@shared/table/SortHead";
import { useRowOrder } from "@shared/table/use-row-order";
import type { BlockContext } from "@shared/markdown/Blocks";
import { Blocks } from "@shared/markdown/Blocks";
import { InlineRuns } from "@shared/markdown/InlineText";
import type { Block } from "@shared/markdown/parse";
import { plainText } from "@shared/markdown/parse";
import { withKeys } from "@shared/ui/keys";
import { IconArrowDownRight, IconArrowUpRight, IconFile, IconFileOff, IconMovie } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { EvidenceImage } from "./EvidenceImage";
import { entriesOfBlocks, indexOfPath, PAIR_SIDES, sideOfPath, type PairSide } from "./evidence-entries";
import { EvidenceViewer } from "./EvidenceViewer";
import { receiptImageUrl } from "./paths";
import type { EvidenceFile } from "./receipt-parts";
import { evidenceParts } from "./receipt-parts";

/** The icon of a file the receipt names: a missing file, a clip, or any other file. */
const fileIcon = (file: EvidenceFile, present: boolean) => {
  if (!present) return IconFileOff;
  return file.form === "clip" ? IconMovie : IconFile;
};

/** A file the receipt names that the app does not draw: its name, where it is, and whether the shift still has it. */
const FileEntry = ({ file, present, onOpen }: Readonly<{ file: EvidenceFile; present: boolean; onOpen?: (() => void) | undefined }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const Icon = fileIcon(file, present);
  const body = (
    <Group gap="xs" wrap="nowrap" data-testid="evidence-file" data-present={present}>
      <Icon size={16} color={present ? "var(--mantine-color-dimmed)" : "var(--mantine-color-orange-6)"} style={{ flex: "none" }} />
      <Text size="sm" style={{ overflowWrap: "anywhere" }}>
        <bdi>{file.label === "" ? file.path : file.label}</bdi>
      </Text>
      <Code dir="ltr">{file.path}</Code>
      {!present && (
        <Badge color="orange" variant="light" style={{ flex: "none" }}>
          {t("receipt.evidence.missing")}
        </Badge>
      )}
    </Group>
  );
  if (onOpen === undefined) return body;
  return (
    <UnstyledButton onClick={onOpen} aria-label={t("receipt.evidence.open", { name: file.label === "" ? file.path : file.label })} data-testid="evidence-open" style={{ width: "100%", textAlign: "start" }}>
      {body}
    </UnstyledButton>
  );
};

/** The arrow by a measure's change: up for a rise, down for a fall, none when it held. */
const ChangeArrow = ({ change }: Readonly<{ change: number }>) => {
  if (change > 0) return <IconArrowUpRight size={14} />;
  return change < 0 ? <IconArrowDownRight size={14} /> : null;
};

/** The evidence by its kind: pictures before and after side by side, the other pictures, clips and files, and measured figures with their change. */
export const ReceiptEvidence = ({ blocks, context, projectId, shiftId, receiptId, item, hasFile }: Readonly<{ blocks: readonly Block[]; context: BlockContext; projectId: string; shiftId: string; receiptId: string; item: string; hasFile: (path: string) => boolean }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const evidence = evidenceParts(blocks);
  // The figures before and after are each in a unit of their own, so only the change compares one row with another.
  const measures = useRowOrder(evidence.measures, { measure: ({ name }) => name, change: ({ change }) => change });
  const entries = entriesOfBlocks(blocks, { item, receiptId });
  const [openIndex, setOpenIndex] = useState<number | null>(null);
  const [startSide, setStartSide] = useState<PairSide>(PAIR_SIDES.before);
  const openPath = (path: string) => {
    const at = indexOfPath(entries, path);
    if (at < 0) return;
    const entry = entries[at];
    setStartSide(entry === undefined ? PAIR_SIDES.before : sideOfPath(entry, path));
    setOpenIndex(at);
  };
  const picture = (file: EvidenceFile, label: string) => {
    const name = label === "" ? file.path : label;
    return <EvidenceImage src={receiptImageUrl(projectId, shiftId, file.path)} label={label} fileName={file.path} onOpen={() => { openPath(file.path); }} openLabel={t("receipt.evidence.open", { name })} />;
  };
  return (
    <Stack gap="md">
      {evidence.pairs.map((pair) => (
        <SimpleGrid key={pair.before.path} cols={{ base: 1, sm: 2 }} spacing="sm" data-testid="evidence-pair">
          {picture(pair.before, pair.before.label === "" ? t("receipt.evidence.before") : pair.before.label)}
          {picture(pair.after, pair.after.label === "" ? t("receipt.evidence.after") : pair.after.label)}
        </SimpleGrid>
      ))}
      {evidence.images.length > 0 && (
        <SimpleGrid cols={{ base: 1, sm: evidence.images.length > 1 ? 2 : 1 }} spacing="sm" data-testid="evidence-gallery">
          {evidence.images.map((file) => (
            <div key={file.path}>{picture(file, file.label)}</div>
          ))}
        </SimpleGrid>
      )}
      {evidence.measures.length > 0 && (
        <Table.ScrollContainer minWidth={360}>
          <Table fz="sm" data-testid="evidence-measures">
            <Table.Thead>
              <Table.Tr>
                <SortHead head={measures.head("measure")}>{t("receipt.evidence.measure")}</SortHead>
                <Table.Th ta="end">{t("receipt.evidence.before")}</Table.Th>
                <Table.Th ta="end">{t("receipt.evidence.after")}</Table.Th>
                <SortHead head={measures.head("change")} atEnd>{t("receipt.evidence.change")}</SortHead>
              </Table.Tr>
            </Table.Thead>
            <Table.Tbody>
              {measures.rows.map((measure) => (
                <Table.Tr key={measure.name}>
                  <Table.Td>{measure.name}</Table.Td>
                  <Table.Td ta="end">{measure.before}</Table.Td>
                  <Table.Td ta="end">{measure.after}</Table.Td>
                  <Table.Td ta="end" data-testid="measure-change">
                    {measure.change === null ? "—" : (
                      <Group gap={2} justify="flex-end" wrap="nowrap">
                        <ChangeArrow change={measure.change} />
                        {`${measure.change > 0 ? "+" : ""}${format.percent(measure.change)}`}
                      </Group>
                    )}
                  </Table.Td>
                </Table.Tr>
              ))}
            </Table.Tbody>
          </Table>
        </Table.ScrollContainer>
      )}
      {[...evidence.clips, ...evidence.files].length > 0 && (
        <Stack gap={4}>
          {evidence.clips.map((file) => (
            <FileEntry key={file.path} file={file} present={hasFile(file.path)} onOpen={() => { openPath(file.path); }} />
          ))}
          {evidence.files.map((file) => (
            <FileEntry key={file.path} file={file} present={hasFile(file.path)} />
          ))}
        </Stack>
      )}
      {withKeys(evidence.unavailable, plainText).map(({ key, item: line }) => (
        <Alert key={key} color="orange" variant="light" icon={<IconFileOff size={16} />} data-testid="evidence-unavailable">
          <Text size="sm">
            <InlineRuns inline={line} context={context} />
          </Text>
        </Alert>
      ))}
      {evidence.rest.length > 0 && <Blocks blocks={evidence.rest} context={context} />}
      <EvidenceViewer projectId={projectId} shiftId={shiftId} entries={entries} openIndex={openIndex} onOpen={setOpenIndex} startSide={startSide} />
    </Stack>
  );
};
