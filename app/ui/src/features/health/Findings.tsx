import type { ProjectHealth, RepairResponse } from "@contracts/health";
import { HEALTH_LEVELS, REPAIR_OUTCOMES } from "@contracts/health";
import { NAMESPACES } from "@core/constants";
import { leftToRight } from "@core/direction";
import { Alert, Badge, Button, Code, Group, Paper, Spoiler, Stack, Text } from "@mantine/core";
import { useQueryClient } from "@tanstack/react-query";
import type { TFunction } from "i18next";
import { useCallback, useState } from "react";
import { useTranslation } from "react-i18next";
import { useRepair } from "./api";
import { AskAgentToFix, CommandDetails } from "@shared/chat/AskAgentToFix";
import { ReportProblem } from "@shared/chat/ReportProblem";
import type { PlacedFinding } from "./health";
import { commandOf, computerFindings, countsOf, findingsOf, LEVEL_COLOURS, LEVEL_ORDER, offersMigration, ownFindings } from "./health";
import { OwnerChoice } from "./OwnerChoice";
import { Fold } from "@shared/ui/parts";
import { useFailureText, saidBy } from "@shared/api/failure";
import { useFormat } from "@shared/format";
import { InlineText } from "@shared/markdown/InlineText";
import { MigrateRecords } from "@shared/projects/MigrateRecords";
import { RESET_VERB, ResetShift } from "@shared/shifts/ResetShift";
import { Difference } from "@shared/templates/Difference";
import { CopyLine } from "@shared/ui/CopyLine";
import { Section } from "@shared/ui/Section";
import { adviceText, foundText } from "./wording";

/** Three lines of small text; a longer "what to do" folds to them, the rest one click away. */
const LONG_TEXT_HEIGHT = 66;

/** The command that notes the person has compared a template with the built-in one: it repairs nothing, so its button says what it is. */
const COMPARED_VERB = "templates";

/** The button that changes how the project's records are kept; afterwards everything read from them is read again. */
const MigrateOffer = ({ project }: Readonly<{ project: { readonly id: string; readonly name: string } }>) => {
  const client = useQueryClient();
  const refresh = useCallback(() => client.invalidateQueries(), [client]);
  return <Group><MigrateRecords project={project} description={`Bring the records of the project ${project.name} to the way Nightshift keeps them now. Refused while a shift is at work in it: that shift has to be stopped first.`} onDone={refresh} /></Group>;
};

/** One finding: how it stands, what was found, what to do, and the button or the command that does it. */
const FindingRow = ({ projectId, name, placed, onFix, fixing }: Readonly<{ projectId: string; name: string; placed: PlacedFinding; onFix: (fix: readonly string[]) => void; fixing: boolean }>) => {
  const { t, i18n } = useTranslation(NAMESPACES.health);
  const { t: tCommon } = useTranslation(NAMESPACES.common);
  const { finding, shifts } = placed;
  const format = useFormat();
  const wording = { i18n, ns: NAMESPACES.health };
  const advice = adviceText(wording, finding);
  const found = foundText(wording, finding);
  /** A command the person runs themselves, on a line of its own that copies it. */
  const toRun = finding.words.values.command;
  const command = finding.fix === null || finding.fix[0] === RESET_VERB || offersMigration(finding) ? null : commandOf(finding.fix);
  return (
    <Paper withBorder radius="md" p="sm" data-testid="health-finding" data-level={finding.level} data-area={finding.area}>
      <Stack gap={6}>
        <Group gap="xs" wrap="wrap">
          <Badge size="sm" variant="light" color={LEVEL_COLOURS[finding.level]}>
            {t(`levels.${finding.level}`)}
          </Badge>
          <Badge size="sm" variant="default" tt="none">
            {t(`areas.${finding.area}`)}
          </Badge>
          {shifts.length > 0 && (
            <Text size="xs" c="dimmed" style={{ overflowWrap: "anywhere" }}>
              {t(shifts.length === 1 ? "shift" : "ofShifts", { shift: format.names(shifts.map((shift) => leftToRight(shift))) })}
            </Text>
          )}
        </Group>
        <Text size="sm" style={{ overflowWrap: "anywhere" }}>
          <InlineText text={found} />
        </Text>
        {typeof toRun === "string" && !found.includes(toRun) && <CopyLine value={toRun} />}
        {advice !== null && (
          <Spoiler maxHeight={LONG_TEXT_HEIGHT} showLabel={tCommon("longText.more")} hideLabel={tCommon("longText.less")} styles={{ control: { fontSize: "var(--mantine-font-size-xs)" } }}>
            <Text size="sm" c="dimmed" style={{ overflowWrap: "anywhere" }}>
              {t("whatToDo")}: <InlineText text={advice} />
            </Text>
          </Spoiler>
        )}
        {finding.difference !== undefined && (
          <Fold title={t("difference")}>
            <Difference lines={finding.difference} />
          </Fold>
        )}
        {finding.choices.length > 0 && <OwnerChoice projectId={projectId} finding={finding} onFix={onFix} fixing={fixing} />}
        {finding.fix !== null && finding.fix[0] === RESET_VERB && <ResetShift projectId={projectId} shift={finding.fix.at(-1) ?? ""} />}
        {offersMigration(finding) && <MigrateOffer project={{ id: projectId, name }} />}
        {command !== null && (
          <Group gap="xs" wrap="wrap" align="center">
            <Button size="compact-sm" loading={fixing} onClick={() => { if (finding.fix !== null) onFix(finding.fix); }}>
              {t(finding.fix?.[0] === COMPARED_VERB ? "compared" : "fix")}
            </Button>
            {/* The advice above often names the very command; it is said once. */}
            {advice?.includes(command) !== true && (
              <>
                <Text size="xs" c="dimmed">
                  {t("fixHint")}
                </Text>
                <Code dir="ltr" data-testid="health-command">
                  {command}
                </Code>
              </>
            )}
          </Group>
        )}
      </Stack>
    </Paper>
  );
};

/** How a repair went, or which program keeps its file open. */
const repairText = ({ heldBy, outcome }: RepairResponse, t: TFunction<typeof NAMESPACES.health>): string => {
  if (heldBy === null) return t(`repaired.${outcome}`);
  return heldBy === "" ? t("heldOpen") : t("heldOpenIn", { program: heldBy });
};

/**
 * One project's findings: what is broken first, then what needs attention; what works is counted
 * and shown on request. What is about the computer is the same in every project, so it waits in a fold
 * under the project's own. A fix a finding names runs when its button is pressed, and the findings
 * are then shown as they stand after it.
 */
export const Findings = ({ health }: Readonly<{ health: ProjectHealth }>) => {
  const { t, i18n } = useTranslation(NAMESPACES.health);
  const repair = useRepair(health.projectId);
  const failure = useFailureText();
  const format = useFormat();
  const [showWorks, setShowWorks] = useState(false);
  const [ran, setRan] = useState<PlacedFinding | null>(null);
  const own = ownFindings(health);
  const counts = countsOf(own);
  const shown = findingsOf(own).filter(({ finding }) => showWorks || finding.level !== HEALTH_LEVELS.works);
  const ofComputer = findingsOf(computerFindings(health)).filter(({ finding }) => showWorks || finding.level !== HEALTH_LEVELS.works);
  const wording = { i18n, ns: NAMESPACES.health };
  const runFix = (placed: PlacedFinding, fix: readonly string[]) => {
    setRan(placed);
    repair.mutate(fix);
  };
  const row = (placed: PlacedFinding, index: number) => (
    <FindingRow key={`${placed.shifts.join(" ")}-${String(index)}-${placed.finding.text}`} projectId={health.projectId} name={health.name} placed={placed} onFix={(fix) => { runFix(placed, fix); }} fixing={repair.isPending && (repair.variables === placed.finding.fix || placed.finding.choices.some(({ fix }) => fix === repair.variables))} />
  );
  const calm = counts.broken === 0 && counts.attention === 0;
  const findingSaid = ran === null ? "" : foundText(wording, ran.finding);
  const commandSaid = repair.variables === undefined ? "" : commandOf(repair.variables);
  const askFix = (said: string) => t("fixMessage", { finding: findingSaid, command: commandSaid, said });
  const english = i18n.getFixedT("en", NAMESPACES.health);
  const findingEnglish = ran === null ? "" : ran.finding.text;
  const reportFix = (said: string) => ({
    happened: english("fixHappened", { finding: findingEnglish }),
    steps: english("fixSteps", { command: commandSaid }),
    error: said,
  });
  return (
    <Stack gap="sm" data-testid="health-findings" data-project={health.projectId}>
      <Section>
        <Group gap="sm" justify="space-between">
          <Group gap="xs" data-testid="health-counts">
            {calm ? (
              <Text size="sm" fw={500} c="teal">{t("allWorks")}</Text>
            ) : (
              LEVEL_ORDER.map((level) => (
                <Badge key={level} variant="light" color={counts[level] === 0 ? "gray" : LEVEL_COLOURS[level]} data-level={level}>
                  {t(`levels.${level}`)} · {format.number(counts[level])}
                </Badge>
              ))
            )}
          </Group>
          {counts.works > 0 && (
            <Button size="compact-xs" variant="subtle" color="gray" onClick={() => { setShowWorks(!showWorks); }}>
              {showWorks ? t("hideWorks") : t("showWorks", { count: counts.works })}
            </Button>
          )}
        </Group>
      </Section>
      {repair.isError && (
        <Alert color="red" variant="light" role="alert">
          <Stack gap="xs">
            <Text size="sm">{t("failed")}</Text>
            <Text size="sm">{failure(repair.error)}</Text>
            <AskAgentToFix projectId={health.projectId} message={askFix(failure(repair.error))} beside={<ReportProblem projectId={health.projectId} {...reportFix(saidBy(repair.error))} />} />
          </Stack>
        </Alert>
      )}
      {repair.data !== undefined && (
        <Alert color={repair.data.outcome === REPAIR_OUTCOMES.done ? "teal" : "orange"} variant="light" role="status" data-testid="health-repair" data-done={repair.data.done} data-outcome={repair.data.outcome}>
          <Stack gap="xs">
            <Text size="sm">{repairText(repair.data, t)}</Text>
            <CommandDetails said={repair.data.said} startsOpen={repair.data.outcome !== REPAIR_OUTCOMES.done} />
            {repair.data.outcome !== REPAIR_OUTCOMES.done && <AskAgentToFix projectId={health.projectId} message={askFix(repair.data.said)} beside={<ReportProblem projectId={health.projectId} {...reportFix(repair.data.said === "" ? english("fixHappened", { finding: findingEnglish }) : repair.data.said)} />} />}
          </Stack>
        </Alert>
      )}
      {shown.map((placed, index) => row(placed, index))}
      {ofComputer.length > 0 && (
        <Fold title={t("ofComputer", { count: ofComputer.length })}>
          <Text size="sm" c="dimmed">
            {t("ofComputerHint")}
          </Text>
          {ofComputer.map((placed, index) => row(placed, index))}
        </Fold>
      )}
    </Stack>
  );
};
