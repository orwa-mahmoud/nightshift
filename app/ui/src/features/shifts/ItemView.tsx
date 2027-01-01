import { CRITERION_ANSWERS, ITEM_SECTIONS, type ItemSectionPart, type ShiftDetail, type ShiftItem } from "@contracts/shifts";
import type { Night } from "./night";
import { NAMESPACES } from "@core/constants";
import { Anchor, Badge, Group, Paper, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { editableOf } from "@shared/items/draft";
import { ItemEditor } from "@shared/items/ItemEditor";
import { Blocks } from "@shared/markdown/Blocks";
import { parseBlocks } from "@shared/markdown/parse";
import { useReceipt } from "@shared/records/api";
import { recordLinks } from "@shared/records/paths";
import { answeredCriteria, criteriaSection, receiptParts } from "@shared/records/receipt-parts";
import { CriteriaList } from "@shared/records/ReceiptSections";
import { Fact, RecordPart } from "@shared/records/RecordPart";
import { partIcon, type RecordSectionEntry, RecordSections } from "@shared/records/RecordSections";
import { IconAdjustments, IconAlignLeft, IconChecks, IconGitCommit, IconHistory, IconListDetails, IconPaperclip, IconTarget, IconUsers, IconUsersGroup, type TablerIcon } from "@tabler/icons-react";
import { type ReactNode, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { useItemFacts } from "./item-facts";
import { canChangeList, isToDo, shiftList } from "./item-changes";
import { HelperLine } from "./HelperLine";
import { helpersIn } from "./night";
import { ItemMark } from "./ItemMark";
import { ItemMenu } from "./ItemMenu";
import { CHANGES_SECTION } from "./item-records";
import { ItemChangesList, useItemPartTitle } from "./ItemChangesList";
import changesClasses from "./item-changes-list.module.css";
import { ItemStanding } from "./ItemStanding";
import { laterKind } from "./LaterRibbon";
import { movedItems } from "./moved-work";
import { PlannedRoles, usePlannedRoles } from "./PlannedAgents";
import { useChangedBy } from "./use-changed-by";
import { useShiftNight } from "./use-shift-night";

interface Props {
  readonly projectId: string;
  readonly shift: ShiftDetail;
  readonly item: ShiftItem;
  readonly timeline: Night | undefined;
  /** The section it opens at; undefined for the first. */
  readonly opensAt?: string | undefined;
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
const Standing = ({ projectId, shift, item, night, onEdit, onChanges }: Pick<Props, "projectId" | "shift" | "item"> & Readonly<{ night: ReturnType<typeof useShiftNight>; onEdit: () => void; /** Opens what changed in it; undefined when nothing did, or it cannot be shown now. */ onChanges: (() => void) | undefined }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const { pace, cast, work } = night;
  const { working, started, startedAt, endedAt, time, tokens, who } = useItemFacts({ shift, work, pace, cast })(item);
  const changedBy = useChangedBy();
  const changed = item.modified !== undefined && item.modified !== item.created;
  const later = laterKind(item);
  const lastChange = [format.dateTime(item.modified ?? ""), ...(item.modifiedBy === undefined ? [] : [changedBy(item.modifiedBy)])].join(" · ");
  const facts: readonly { readonly label: string; readonly said: ReactNode }[] = [
    { label: t("listColumns.who"), said: who },
    { label: t("listColumns.started"), said: startedAt === undefined ? "" : format.dateTime(startedAt) },
    { label: t("listColumns.ended"), said: endedAt === undefined ? "" : format.dateTime(endedAt) },
    { label: t("listColumns.time"), said: time },
    { label: t("listColumns.usage"), said: tokens === undefined ? "" : t("receiptCard.usage", { tokens: format.compact(tokens) }) },
    ...(item.created === undefined ? [] : [{ label: t("later.created"), said: format.dateTime(item.created) }]),
    ...(changed ? [{ label: t("later.modified"), said: onChanges === undefined ? lastChange : <Anchor component="button" type="button" size="sm" ta="start" onClick={onChanges}>{lastChange}</Anchor> }] : []),
  ].filter(({ said }) => said !== "");
  return (
    <Paper withBorder radius="md" p="md" component="section" aria-label={t("itemWindow.label")}>
      <Group justify="space-between" align="flex-start" wrap="nowrap">
      <Group gap="xl" align="flex-start" style={{ rowGap: "var(--mantine-spacing-xs)" }}>
        <Fact label={t("listColumns.state")}>
          <ItemStanding projectId={projectId} item={item} draft={movedItems(shift).get(item.id)} working={working} started={started} size="sm" />
        </Fact>
        {facts.map(({ label, said }) => <Fact key={label} label={label}>{said}</Fact>)}
      </Group>
      <Group gap="xs" wrap="nowrap" style={{ flex: "none" }}>
        {later === "added" && <Badge variant="light" color="teal">{t("later.added")}</Badge>}
        {later === "changed" && (onChanges === undefined ? <Badge variant="light" color="grape">{t("later.changed")}</Badge> : <Badge component="button" type="button" variant="light" color="grape" className={changesClasses.opens} onClick={onChanges}>{t("later.changed")}</Badge>)}
        <ItemMenu projectId={projectId} shift={shift} item={item} work={work} onEdit={onEdit} />
      </Group>
      </Group>
      <ItemMark shift={shift} item={item} explained />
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
export const ItemView = ({ projectId, shift, item, timeline, opensAt }: Props) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const titleOf = useItemPartTitle();
  const links = useMemo(() => recordLinks(projectId, shift.punchList ?? null), [projectId, shift.punchList]);
  const night = useShiftNight(shift, timeline);
  const roles = usePlannedRoles(projectId, shift, item, night.cast);
  const helpers = useMemo(() => helpersIn(timeline?.events ?? []).filter(({ itemId }) => itemId === item.id), [timeline, item.id]);
  const [editing, setEditing] = useState(false);
  const [picked, setPicked] = useState<string | null>(opensAt ?? null);
  const changes = item.changes ?? 0;
  const editable = editableOf(item);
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
  const rest = written.filter(({ part }) => part !== ITEM_SECTIONS.what);
  const afterCommit = rest.findIndex(({ part }) => part === ITEM_SECTIONS.commit) + 1 || rest.length;
  const sections: readonly RecordSectionEntry[] = [
    ...written.filter(({ part }) => part === ITEM_SECTIONS.what),
    ...(item.criteria.length === 0 ? [] : [{ key: "done", title: t("itemView.done"), icon: partIcon(IconTarget), content: <DoneWhen projectId={projectId} shift={shift} item={item} /> }]),
    ...(roles.length === 0 ? [] : [{ key: "who", title: t("itemView.who"), icon: partIcon(IconUsers), content: <RecordPart title={t("itemView.who")} part="who"><PlannedRoles roles={roles} /></RecordPart> }]),
    ...(helpers.length === 0 ? [] : [{ key: "helpers", title: t("helper.title"), icon: partIcon(IconUsersGroup), content: <RecordPart title={t("helper.title")} part="helpers"><Stack gap="md">{helpers.map((helper) => <HelperLine key={helper.id} helper={helper} itemNumber={item.number} onItem />)}</Stack></RecordPart> }]),
    ...rest.slice(0, afterCommit),
    ...(changes === 0 ? [] : [{ key: CHANGES_SECTION, title: t("itemChanges.title"), icon: partIcon(IconHistory), count: changes, content: <RecordPart title={t("itemChanges.title")} part={CHANGES_SECTION}><ItemChangesList projectId={projectId} shiftId={shift.id} itemId={item.id} /></RecordPart> }]),
    ...rest.slice(afterCommit),
  ];
  const isEditing = editing && editable !== null && canChangeList(shift) && isToDo(item);
  const standing = <Standing projectId={projectId} shift={shift} item={item} night={night} onEdit={() => { setEditing(true); }} onChanges={changes === 0 || isEditing ? undefined : () => { setPicked(CHANGES_SECTION); }} />;
  const titleOnly = written.length === 0 && item.criteria.length === 0 && <Text size="sm" c="dimmed">{t("itemView.titleOnly")}</Text>;
  if (isEditing) {
    return (
      <Stack gap="md" data-testid="item-view">
        {standing}
        <Paper withBorder radius="md" p="md">
          <ItemEditor list={shiftList(projectId, shift.id)} item={editable} fields={shift.itemFields ?? []} onClose={() => { setEditing(false); }} />
        </Paper>
      </Stack>
    );
  }
  return (
    <div data-testid="item-view">
      {sections.length === 0 ? <Stack gap="md">{standing}{titleOnly}</Stack> : <RecordSections label={t("itemView.list")} sections={sections} above={standing} below={titleOnly} from={{ picked, onPick: setPicked }} />}
    </div>
  );
};
