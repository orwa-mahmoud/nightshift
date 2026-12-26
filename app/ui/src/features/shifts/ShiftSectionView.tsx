import { SHIFT_STATES, type ShiftDetail } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Group, Stack } from "@mantine/core";
import { PageAction } from "@shared/ui/PageActions";
import { IconArrowsMaximize } from "@tabler/icons-react";
import { QueryState } from "@shared/ui/QueryState";
import { useTranslation } from "react-i18next";
import { useSearchParams } from "react-router";
import { SETTING_PARAM } from "@shared/project-tabs";
import type { useComputerUse, useTimeline } from "./api";
import { Competitions } from "./Competitions";
import { ComputerUsePanel } from "./ComputerUsePanel";
import { ItemCards } from "./ItemCards";
import { ShiftMoments } from "./ShiftMoments";
import { LOG_RECORDS, type LogRecord, ReceiptList, Snags } from "./shift-records";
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
import { RuleSettings } from "@shared/settings/RuleSettings";
import { ShiftChanges } from "./ShiftChanges";
import type { ListView } from "./list-view";
import { SECTIONS, type ShiftSection } from "./shift-sections";
import type { useShiftNight } from "./use-shift-night";

/** The shift's timeline the plugin draws in the shift's receipts folder. */
const TIMELINE_IMAGE = "timeline.svg";

interface Props {
  readonly section: ShiftSection;
  readonly listView: ListView;
  readonly projectId: string;
  readonly shift: ShiftDetail;
  readonly night: ReturnType<typeof useShiftNight>;
  readonly timeline: ReturnType<typeof useTimeline>;
  readonly computer: ReturnType<typeof useComputerUse>;
  readonly decisions: ReturnType<typeof useShiftDecisions>;
  readonly onOpenReceipt: (receiptId: string) => void;
  readonly onOpenLog: (log: LogRecord) => void;
  readonly onOpenDecision: OpensDecision;
  readonly onFullDecision: OpensDecision;
}

/** The section of a shift's page the person chose. */
export const ShiftSectionView = ({ section, listView, projectId, shift, night, timeline, computer, decisions, onOpenReceipt, onOpenLog, onOpenDecision, onFullDecision }: Props) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { t: tCommon } = useTranslation();
  const [params] = useSearchParams();
  const { own, now, pace, cast, work } = night;
  const fullView = (label: string, open: () => void) => (
    <PageAction label={`${tCommon("record.full")}: ${label}`} icon={<IconArrowsMaximize size={16} />} onClick={open} />
  );
  return (
    <>
      {section === SECTIONS.items && <ItemCards projectId={projectId} shift={shift} work={work} cast={cast} timeline={timeline.data} pace={pace} layout={listView} onOpen={onOpenReceipt} />}
      {section === SECTIONS.items && <Competitions projectId={projectId} shift={shift} />}
      {section === SECTIONS.timeline && (
        <Stack gap="md">
          <EvidenceImage src={receiptImageUrl(projectId, shift.id, TIMELINE_IMAGE)} label={t("tabs.timeline")} version={shift.state === SHIFT_STATES.armed ? now : undefined} optional />
          <QueryState isPending={timeline.isPending} error={timeline.error} hasData={timeline.data !== undefined} onRetry={() => void timeline.refetch()}>
            <ShiftMoments shift={shift} events={own} decisions={decisions} empty={t("noMoments")} onOpenDecision={onOpenDecision} />
          </QueryState>
        </Stack>
      )}
      {section === SECTIONS.decisions && (
        <QueryState isPending={timeline.isPending} error={timeline.error} hasData={timeline.data !== undefined} onRetry={() => void timeline.refetch()}>
          <Stack gap="lg">
            <ShiftDecisionCards projectId={projectId} found={decisions} empty={t("noDecisions")} layout={listView} onOpen={onOpenDecision} onFull={onFullDecision} />
            <ShiftNotices projectId={projectId} shift={shift} />
          </Stack>
        </QueryState>
      )}
      {section === SECTIONS.receipts && <ReceiptList shift={shift} projectId={projectId} work={work} cast={cast} pace={pace} layout={listView} onOpen={onOpenReceipt} />}
      {section === SECTIONS.gates && (
        <Section title={t("sections.gates")}>
          {shift.checking && <CheckingLine checking={shift.checking} live={shift.state === SHIFT_STATES.armed && shift.open > 0} />}
          <GateHistory checks={shift.checks} items={shift.items} onOpenItem={(item) => { if (item.receiptId !== null) onOpenReceipt(item.receiptId); }} />
        </Section>
      )}
      {section === SECTIONS.changes && (
        <Section title={t("sections.changes")}>
          <ShiftChanges projectId={projectId} shiftId={shift.id} />
        </Section>
      )}
      {section === SECTIONS.computer && (
        <Section title={t("sections.computer")}>
          <ComputerUsePanel projectId={projectId} shift={shift} query={computer} />
        </Section>
      )}
      {section === SECTIONS.settings && (
        <Section title={t("sections.settings")}>
          <RuleSettings projectId={projectId} place={{ kind: "shift", shiftId: shift.id }} opensAt={params.get(SETTING_PARAM)} />
        </Section>
      )}
      {section === SECTIONS.findings && (
        <Section title={t("sections.snags")}>
          {shift.snags !== null && (
            <Group gap="xs">
              <OpenFileLink projectId={projectId} path={shift.snags.path} />
              {fullView(t("sections.snags"), () => { onOpenLog(LOG_RECORDS.snags); })}
            </Group>
          )}
          <Snags projectId={projectId} shift={shift} layout={listView} />
        </Section>
      )}
      {section === SECTIONS.log && (
        <Section title={t("sections.log")}>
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
