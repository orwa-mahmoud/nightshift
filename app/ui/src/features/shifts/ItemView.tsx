import { CRITERION_ANSWERS, ITEM_SECTIONS, type ItemSection, type ItemSectionPart, type ShiftDetail, type ShiftItem } from "@contracts/shifts";
import type { TimelineResponse } from "@contracts/timeline";
import { NAMESPACES } from "@core/constants";
import { Group, Paper, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { Blocks } from "@shared/markdown/Blocks";
import { parseBlocks } from "@shared/markdown/parse";
import { useReceipt } from "@shared/records/api";
import { recordLinks } from "@shared/records/paths";
import { answeredCriteria, criteriaSection, receiptParts } from "@shared/records/receipt-parts";
import { CriteriaList } from "@shared/records/ReceiptSections";
import { Fact, RecordPart } from "@shared/records/RecordPart";
import { partIcon, type RecordSectionEntry, RecordSections } from "@shared/records/RecordSections";
import { IconAdjustments, IconAlignLeft, IconChecks, IconGitCommit, IconListDetails, IconPaperclip, IconTarget, IconUsers, type TablerIcon } from "@tabler/icons-react";
import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { useItemFacts } from "./item-facts";
import { ItemStanding } from "./ItemStanding";
import { movedItems } from "./moved-work";
import { PlannedRoles, usePlannedRoles } from "./PlannedAgents";
import { useShiftNight } from "./use-shift-night";

interface Props {
  readonly projectId: string;
  readonly shift: ShiftDetail;
  readonly item: ShiftItem;
  readonly timeline: TimelineResponse | undefined;
}

/** The icon each section has in the list. */
const SECTION_ICONS: Readonly<Record<ItemSectionPart, TablerIcon>> = {
  [ITEM_SECTIONS.what]: IconListDetails,
  [ITEM_SECTIONS.own]: IconAlignLeft,
  [ITEM_SECTIONS.verify]: IconChecks,
  [ITEM_SECTIONS.evidence]: IconPaperclip,
  [ITEM_SECTIONS.commit]: IconGitCommit,
  [ITEM_SECTIONS.setup]: IconAdjustments,
};

/** How the item stands, when it was worked, for how long and with how many tokens. */
const Standing = ({ projectId, shift, item, timeline }: Props) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const { pace, cast, work } = useShiftNight(shift, timeline);
  const { working, started, startedAt, endedAt, time, tokens } = useItemFacts({ shift, work, pace, cast })(item);
  const facts = [
    { label: t("listColumns.started"), said: startedAt === undefined ? "" : format.dateTime(startedAt) },
    { label: t("listColumns.ended"), said: endedAt === undefined ? "" : format.dateTime(endedAt) },
    { label: t("listColumns.time"), said: time },
    { label: t("listColumns.usage"), said: tokens === undefined ? "" : t("receiptCard.usage", { tokens: format.compact(tokens) }) },
  ].filter(({ said }) => said !== "");
  return (
    <Paper withBorder radius="md" p="md" component="section" aria-label={t("itemWindow.label")}>
      <Group gap="xl" align="flex-start" style={{ rowGap: "var(--mantine-spacing-xs)" }}>
        <Fact label={t("listColumns.state")}>
          <ItemStanding projectId={projectId} item={item} draft={movedItems(shift).get(item.id)} working={working} started={started} size="sm" />
        </Fact>
        {facts.map(({ label, said }) => <Fact key={label} label={label}>{said}</Fact>)}
      </Group>
    </Paper>
  );
};

/** What the item counts as done, each with its receipt's answer once it has one. */
const DoneWhen = ({ projectId, shift, item }: Pick<Props, "projectId" | "shift" | "item">) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const receipt = useReceipt(projectId, shift.id, item.receiptId);
  const links = useMemo(() => recordLinks(projectId, receipt.data?.path ?? null), [projectId, receipt.data?.path]);
  const answers = useMemo(() => (receipt.data === undefined ? null : (criteriaSection(receiptParts(receipt.data.markdown).sections)?.blocks ?? [])), [receipt.data]);
  const answered = answers === null ? null : answeredCriteria(item.criteria, answers);
  const met = answered?.filter(({ answer }) => answer === CRITERION_ANSWERS.met).length ?? 0;
  return (
    <RecordPart title={t("itemView.done")} part="done" aside={answered !== null && <Text size="sm" c={met === answered.length ? "teal" : "dimmed"} fw={500}>{t("receipt.criteria.metOf", { met, total: answered.length })}</Text>}>
      {answered === null ? (
        <Stack gap="xs" component="ol" m={0} ps="lg">
          {item.criteria.map((criterion) => <Text key={criterion} component="li" size="sm" style={{ overflowWrap: "anywhere" }}>{criterion}</Text>)}
        </Stack>
      ) : (
        <CriteriaList criteria={answered} context={links} />
      )}
    </RecordPart>
  );
};

/** One item of a shift as it was planned: how it stands, then one section at a time, those its template adds included. */
export const ItemView = ({ projectId, shift, item, timeline }: Props) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { t: tPlans } = useTranslation(NAMESPACES.plans);
  const links = useMemo(() => recordLinks(projectId, shift.punchList ?? null), [projectId, shift.punchList]);
  const roles = usePlannedRoles(projectId, shift, item);
  const titleOf = ({ part, name }: ItemSection): string => {
    if (part === ITEM_SECTIONS.own) return name ?? "";
    return part === ITEM_SECTIONS.setup ? t("itemView.setup") : tPlans(`edit.${part}`);
  };
  const written = (item.sections ?? []).map((section) => {
    const title = titleOf(section);
    return {
      key: `${section.part}-${section.name ?? ""}`,
      part: section.part,
      title,
      icon: partIcon(SECTION_ICONS[section.part]),
      content: (
        <RecordPart title={title} part={section.part}>
          <Text component="div" size="sm">
            <Blocks blocks={parseBlocks(section.text)} context={links} />
          </Text>
        </RecordPart>
      ),
    };
  });
  const sections: readonly RecordSectionEntry[] = [
    ...written.filter(({ part }) => part === ITEM_SECTIONS.what),
    ...(item.criteria.length === 0 ? [] : [{ key: "done", title: t("itemView.done"), icon: partIcon(IconTarget), content: <DoneWhen projectId={projectId} shift={shift} item={item} /> }]),
    ...(roles.length === 0 ? [] : [{ key: "who", title: t("itemView.who"), icon: partIcon(IconUsers), content: <RecordPart title={t("itemView.who")} part="who"><PlannedRoles roles={roles} /></RecordPart> }]),
    ...written.filter(({ part }) => part !== ITEM_SECTIONS.what),
  ];
  const standing = <Standing projectId={projectId} shift={shift} item={item} timeline={timeline} />;
  const titleOnly = written.length === 0 && item.criteria.length === 0 && <Text size="sm" c="dimmed">{t("itemView.titleOnly")}</Text>;
  return (
    <div data-testid="item-view">
      {sections.length === 0 ? <Stack gap="md">{standing}{titleOnly}</Stack> : <RecordSections label={t("itemView.list")} sections={sections} above={standing} below={titleOnly} />}
    </div>
  );
};
