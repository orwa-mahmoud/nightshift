import { SHIFT_STATES, type ShiftDetail } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Group, Stack } from "@mantine/core";
import { PageAction } from "@shared/ui/PageActions";
import { IconArrowsMaximize } from "@tabler/icons-react";
import { QueryState } from "@shared/ui/QueryState";
import { useCallback } from "react";
import { useTranslation } from "react-i18next";
import { useSearchParams } from "react-router";
import { SETTING_PARAM } from "@shared/project-tabs";
import type { useComputerUse, useTimeline } from "./api";
import { Competitions } from "./Competitions";
import { TermsCard } from "./contract/TermsCard";
import { TERMS } from "./contract/TermsDialog";
import { ShiftTeam } from "./contract/ShiftTeam";
import { ComputerUsePanel } from "./ComputerUsePanel";
import { CHANGES_SECTION, ITEM_TABS, type OpensItem } from "./item-records";
import { ItemCards } from "./ItemCards";
import { ShiftMoments } from "./ShiftMoments";
import { ShiftFindings } from "./shift-findings";
import { LOG_RECORDS, type LogRecord, ReceiptList } from "./shift-records";
import type { useShiftDecisions } from "./shift-decisions";
import { ShiftDecisionCards, ShiftNotices } from "./shift-decisions";
import type { OpensDecision } from "@shared/decisions/DecisionCard";
import { EvidenceImage } from "@shared/records/EvidenceImage";
import { CheckingLine } from "./CheckingLine";
import { GateHistory } from "@shared/records/GateChecks";
import { receiptImageUrl } from "@shared/records/paths";
import { OpenFileLink } from "@shared/records/RecordReader";
import { ShiftLogView } from "@shared/records/ShiftLogView";
import { Section } from "@shared/ui/Section";
import { HeldParts } from "@shared/profiles/HeldParts";
import { HeldProfileCopy } from "@shared/settings/fields/ChoiceField";
import { RuleSettings } from "@shared/settings/RuleSettings";
import { ShiftChanges } from "./ShiftChanges";
import { ShiftEvidence } from "./ShiftEvidence";
import { useListView } from "./list-view";
import { SECTIONS, type ShiftSection } from "./shift-sections";
import type { useShiftNight } from "./use-shift-night";

/** The shift's timeline the plugin draws in the shift's receipts folder. */
const TIMELINE_IMAGE = "timeline.svg";

interface Props {
  readonly section: ShiftSection;
  readonly projectId: string;
  readonly shift: ShiftDetail;
  readonly night: ReturnType<typeof useShiftNight>;
  readonly timeline: ReturnType<typeof useTimeline>;
  readonly computer: ReturnType<typeof useComputerUse>;
  readonly decisions: ReturnType<typeof useShiftDecisions>;
  readonly onOpenItem: OpensItem;
  readonly onOpenReceipt: (receiptId: string) => void;
  readonly onOpenLog: (log: LogRecord) => void;
  readonly onOpenDecision: OpensDecision;
  readonly onFullDecision: OpensDecision;
}

/** The section of a shift's page the person chose. */
export const ShiftSectionView = ({ section, projectId, shift, night, timeline, computer, decisions, onOpenItem, onOpenReceipt, onOpenLog, onOpenDecision, onFullDecision }: Props) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { t: tCommon } = useTranslation();
  const [params] = useSearchParams();
  const { own, now, pace, cast, work } = night;
  const [listView, showListView] = useListView();
  const lists = { layout: listView, onLayout: showListView };
  const openFindings = useCallback((id: string) => { onOpenItem(id, ITEM_TABS.findings); }, [onOpenItem]);
  const openChanges = useCallback((id: string) => { onOpenItem(id, ITEM_TABS.plan, CHANGES_SECTION); }, [onOpenItem]);
  const fullView = (label: string, open: () => void) => (
    <PageAction label={`${tCommon("record.full")}: ${label}`} icon={<IconArrowsMaximize size={16} />} onClick={open} />
  );
  return (
    <>
      {section === SECTIONS.items && <TermsCard terms={TERMS.contract} projectId={projectId} shift={shift} />}
      {/* A choice that waits for the person is not left below the items. */}
      {section === SECTIONS.items && <Competitions projectId={projectId} shift={shift} waiting />}
      {section === SECTIONS.items && <ItemCards projectId={projectId} shift={shift} work={work} cast={cast} timeline={timeline.data} pace={pace} {...lists} onOpen={(id) => { onOpenItem(id, ITEM_TABS.plan); }} />}
      {section === SECTIONS.items && <Competitions projectId={projectId} shift={shift} />}
      {section === SECTIONS.timeline && (
        <Stack gap="md">
          <EvidenceImage src={receiptImageUrl(projectId, shift.id, TIMELINE_IMAGE)} label={t("tabs.timeline")} version={shift.state === SHIFT_STATES.armed ? now : undefined} optional />
          <QueryState isPending={timeline.isPending} error={timeline.error} hasData={timeline.data !== undefined} onRetry={() => void timeline.refetch()}>
            <ShiftMoments projectId={projectId} shift={shift} events={own} decisions={decisions} empty={t("noMoments")} onOpenDecision={onOpenDecision} onOpenChanges={openChanges} />
          </QueryState>
        </Stack>
      )}
      {section === SECTIONS.decisions && (
        <QueryState isPending={timeline.isPending} error={timeline.error} hasData={timeline.data !== undefined} onRetry={() => void timeline.refetch()}>
          <Stack gap="lg">
            <ShiftDecisionCards projectId={projectId} found={decisions} empty={t("noDecisions")} {...lists} onOpen={onOpenDecision} onFull={onFullDecision} />
            <ShiftNotices projectId={projectId} shift={shift} />
          </Stack>
        </QueryState>
      )}
      {section === SECTIONS.receipts && <ReceiptList shift={shift} projectId={projectId} work={work} cast={cast} pace={pace} {...lists} onOpen={onOpenReceipt} />}
      {section === SECTIONS.evidence && <ShiftEvidence projectId={projectId} shift={shift} onOpenItem={(id) => { onOpenItem(id, ITEM_TABS.evidence); }} />}
      {section === SECTIONS.gates && <TermsCard terms={TERMS.gates} projectId={projectId} shift={shift} />}
      {section === SECTIONS.gates && (
        <Section>
          {shift.checking && <CheckingLine checking={shift.checking} live={shift.state === SHIFT_STATES.armed && shift.open > 0} />}
          <GateHistory checks={shift.checks} items={shift.items} onOpenItem={(item) => { onOpenItem(item.id, ITEM_TABS.ran); }} />
        </Section>
      )}
      {section === SECTIONS.changes && (
        <Section>
          <ShiftChanges projectId={projectId} shiftId={shift.id} />
        </Section>
      )}
      {section === SECTIONS.computer && (
        <Section>
          <ComputerUsePanel projectId={projectId} shift={shift} query={computer} />
        </Section>
      )}
      {section === SECTIONS.settings && <ShiftTeam projectId={projectId} shift={shift} />}
      {section === SECTIONS.settings && (
        <Section>
          <HeldProfileCopy value={shift.profile ?? null}>
            <RuleSettings projectId={projectId} place={{ kind: "shift", shiftId: shift.id }} opensAt={params.get(SETTING_PARAM)} underProfile={shift.profile != null && <HeldParts projectId={projectId} held={shift.profile} of="shift" />} />
          </HeldProfileCopy>
        </Section>
      )}
      {section === SECTIONS.findings && (
        <ShiftFindings projectId={projectId} shift={shift} onOpenItem={openFindings} {...lists} />
      )}
      {section === SECTIONS.log && (
        <Section>
          {shift.shiftLog !== null && (
            <Group gap="xs">
              <OpenFileLink projectId={projectId} path={shift.shiftLog.path} />
              {fullView(t("sections.log"), () => { onOpenLog(LOG_RECORDS.shiftLog); })}
            </Group>
          )}
          <ShiftLogView lines={shift.shiftLog?.lines ?? []} />
        </Section>
      )}
    </>
  );
};
