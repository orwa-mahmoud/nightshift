import type { FiledShift } from "@contracts/history";
import { NAMESPACES } from "@core/constants";
import { SimpleGrid, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import type { BlockContext } from "@shared/markdown/Blocks";
import { Blocks } from "@shared/markdown/Blocks";
import { InlineRuns } from "@shared/markdown/InlineText";
import type { Block, Inline } from "@shared/markdown/parse";
import { parseInline, plainText, recordParts } from "@shared/markdown/parse";
import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { Fact, RecordPart } from "./RecordPart";

/** A short label, a colon and what it says; a sentence that happens to hold a colon is not a fact. */
const FACT = /^([^:.,;!?\n]{1,48}):\s+(\S[\s\S]*)$/;

interface FactLine {
  readonly label: string;
  readonly value: readonly Inline[];
  readonly children: readonly Block[];
}

/** A list whose every line reads `Label: value`, as the facts it states; null for any other block. */
const factsOf = (blocks: readonly Block[]): readonly FactLine[] | null => {
  const [only, ...more] = blocks;
  if (only?.kind !== "list" || more.length > 0) return null;
  const facts = only.items.map((item) => {
    const first = item.inline[0];
    const stated = first?.kind === "text" ? FACT.exec(first.text) : null;
    if (stated === null) return null;
    return { label: (stated[1] ?? "").trim(), value: [...parseInline(stated[2] ?? ""), ...item.inline.slice(1)], children: item.children };
  });
  return facts.every((fact) => fact !== null) ? facts : null;
};

/**
 * A record as summary cards: what it opens with, then one card a section. A section that is a list
 * of `Label: value` lines is set out as its facts; any other reads as its text.
 */
export const SummaryCards = ({ markdown, context = {} }: Readonly<{ markdown: string; context?: BlockContext }>) => {
  const { t } = useTranslation();
  const parts = useMemo(() => recordParts(markdown), [markdown]);
  return (
    <Stack gap="md" data-testid="summary-cards">
      {parts.lead.length > 0 && (
        <RecordPart title={t("record.summary")} part="summary">
          <Blocks blocks={parts.lead} context={context} />
        </RecordPart>
      )}
      {parts.sections.map((section, index) => {
        const facts = factsOf(section.blocks);
        return (
          <RecordPart key={`${String(index)}-${section.heading}`} title={section.heading} part={facts === null ? "text" : "facts"}>
            {facts === null ? (
              <Blocks blocks={section.blocks} context={context} />
            ) : (
              <SimpleGrid cols={{ base: 1, sm: 2 }} spacing="sm">
                {facts.map((fact) => (
                  <Fact key={fact.label} label={fact.label}>
                    <InlineRuns inline={fact.value} context={context} />
                    {fact.children.length > 0 && <Blocks blocks={fact.children} context={context} gap={2} />}
                  </Fact>
                ))}
              </SimpleGrid>
            )}
          </RecordPart>
        );
      })}
    </Stack>
  );
};

/** The fields of a filed shift's entry, in the order a person reads them, by the group each belongs to. */
const ENTRY_GROUPS = {
  outcome: ["outcome", "ending", "duration", "usage", "openItems"],
  work: ["objective", "contracts", "verification", "sources", "limits"],
  place: ["host", "shiftId", "workTarget", "branch", "base", "commits", "evidence"],
  notes: ["earlier", "recordGaps"],
} as const satisfies Readonly<Record<string, readonly (keyof FiledShift)[]>>;

/** One filed shift's history entry as summary cards: how it ended, what it set out to do, where it ran, and what the record lacks. */
export const HistoryEntryCards = ({ entry }: Readonly<{ entry: FiledShift }>) => {
  const { t } = useTranslation(NAMESPACES.history);
  const format = useFormat();
  return (
    <Stack gap="md" data-testid="history-entry">
      {entry.version !== null && (
        <Text size="sm" c="dimmed">
          {t("entry.version", { version: entry.version })}
        </Text>
      )}
      {Object.entries(ENTRY_GROUPS).map(([group, fields]) => {
        const stated = fields.filter((field) => entry[field] !== null);
        if (stated.length === 0) return null;
        return (
          <RecordPart key={group} title={t(`entry.groups.${group as keyof typeof ENTRY_GROUPS}`)} part={group}>
            <SimpleGrid cols={{ base: 1, sm: 2 }} spacing="sm">
              {stated.map((field) => (
                <Fact key={field} label={t(`entry.fields.${field}`)}>
                  {field === "duration" ? format.span(entry[field]) : <bdi>{plainText(parseInline(entry[field] ?? ""))}</bdi>}
                </Fact>
              ))}
            </SimpleGrid>
          </RecordPart>
        );
      })}
    </Stack>
  );
};
