import type { ReceiptDocument, RunDiffResponse } from "@contracts/runs";
import { RUN_PATHS } from "@contracts/runs";
import { TIMELINE_KINDS } from "@contracts/timeline";
import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { Badge, Button, Code, Group, ScrollArea, SimpleGrid, Stack, Text } from "@mantine/core";
import { getJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { useAction } from "@shared/catalog/context";
import { PageAction, PageHeading } from "@shared/ui/PageActions";
import { useProjectTrail } from "@shared/projects/project-trail";
import { IconCube, IconFileText, IconGavel, IconGitCompare, IconLayoutGrid, IconReceipt, IconTimelineEvent } from "@tabler/icons-react";
import { QueryState } from "@shared/ui/QueryState";
import { readableMarkdown } from "@shared/ui/readable-markdown";
import { StateView } from "@shared/ui/StateView";
import { type ReactNode, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate, useParams } from "react-router";
import { useViewParam } from "@shared/hooks/use-view-param";
import { ViewSwitch } from "@shared/ui/ViewSwitch";
import { RUNS_PAGE_PATHS } from "./paths";
import { useRun, useRunDiff, useTimeline } from "./api";
import { paceOf } from "./run-insights";
import { ItemCards, Moments, RunHero, RunMeta } from "./run-overview";
import { RUN_STATE_COLORS } from "./RunsPanel";
import { ReceiptDrawer, RunActions, Section } from "./run-panels";
import { ReceiptImage } from "./receipt-markdown";
import { withKeys } from "@shared/ui/keys";

/** How much of a patch an agent reads back from run.diff, so a large change does not flood its context. */
const AGENT_PATCH_CHARS = 20_000;

/** The shift's timeline the plugin draws in the run's receipts folder. */
const TIMELINE_IMAGE = "timeline.svg";

const SECTIONS = { items: "items", timeline: "timeline", decisions: "decisions", receipts: "receipts", changes: "changes", log: "log" } as const;
type RunSection = (typeof SECTIONS)[keyof typeof SECTIONS];
const SECTION_ICONS: Readonly<Record<RunSection, ReactNode>> = {
  [SECTIONS.items]: <IconLayoutGrid size={16} />,
  [SECTIONS.timeline]: <IconTimelineEvent size={16} />,
  [SECTIONS.decisions]: <IconGavel size={16} />,
  [SECTIONS.receipts]: <IconReceipt size={16} />,
  [SECTIONS.changes]: <IconGitCompare size={16} />,
  [SECTIONS.log]: <IconFileText size={16} />,
};
const DECISION_KINDS = new Set<string>([TIMELINE_KINDS.decisionParked, TIMELINE_KINDS.decisionAnswered]);

/** What the run changed on its branch, read from Git when the person or an agent asks for it. */
const Changes = ({ projectId, runId, shown, onShow }: Readonly<{ projectId: string; runId: string; shown: boolean; onShow: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const diff = useRunDiff(projectId, runId, shown);
  if (!shown) {
    return (
      <Group>
        <Button size="xs" variant="light" onClick={onShow}>
          {t("changes.show")}
        </Button>
      </Group>
    );
  }
  const data = diff.data;
  return (
    <QueryState isPending={diff.isPending} error={diff.error} hasData={diff.data !== undefined} onRetry={() => void diff.refetch()}>
      {data?.diff === null && <StateView state={{ kind: "failed", message: data.problem ?? "" }} />}
      {data?.diff != null && (
        <Stack gap="xs" data-testid="run-changes">
          <Text size="xs" c="dimmed" dir="ltr">
            {t("changes.range", { branch: data.diff.branch, base: data.diff.base.slice(0, 8) })}
          </Text>
          {data.diff.patch === "" ? (
            <Text size="sm" c="dimmed">
              {t("changes.none")}
            </Text>
          ) : (
            <>
              <Code block dir="ltr">
                {data.diff.stat}
              </Code>
              <ScrollArea.Autosize mah={480}>
                <Code block dir="ltr" style={{ whiteSpace: "pre" }}>
                  {data.diff.patch}
                </Code>
              </ScrollArea.Autosize>
              {data.diff.truncated && (
                <Text size="xs" c="dimmed">
                  {t("changes.truncated")}
                </Text>
              )}
            </>
          )}
        </Stack>
      )}
    </QueryState>
  );
};

/**
 * One run: its name and state, then the night at a glance (items done, the time it took, who worked
 * it), then one section at a time: its items, moments, decisions, receipts, changes and log.
 */
export const RunPage = () => {
  const { t } = useTranslation(NAMESPACES.runs);
  const { projectId = "", runId = "" } = useParams();
  const trail = useProjectTrail(projectId);
  const navigate = useNavigate();
  const floorPath = fillPath(RUNS_PAGE_PATHS.floor, { projectId, runId });

  useAction(
    () => ({
      descriptor: {
        key: "run.floor",
        kind: ACTION_KINDS.navigate,
        description: "Show the open run on the 3D floor, where its night replays from its timeline.",
        arguments: { type: "object", properties: {}, required: [], additionalProperties: false },
      },
      run: async () => navigate(floorPath),
    }),
    [floorPath, navigate],
  );
  const run = useRun(projectId, runId);
  const timeline = useTimeline(projectId, runId);
  const events = useMemo(() => timeline.data?.events ?? [], [timeline.data]);
  const pace = useMemo(() => paceOf(events), [events]);
  const [section, show] = useViewParam<RunSection>("section", Object.values(SECTIONS));
  const [receiptId, setReceiptId] = useState<string | null>(null);
  const [changesShown, setChangesShown] = useState(false);
  const receiptIds = run.data?.receipts.map((receipt) => receipt.id) ?? [];

  useAction(
    () => ({
      descriptor: {
        key: "run.receipt",
        kind: ACTION_KINDS.navigate,
        description: "Open one of the open run's receipts: what was done for an item, how it was checked, and what is still open.",
        arguments: {
          type: "object",
          properties: { receiptId: { type: "string", enum: receiptIds.length === 0 ? [""] : receiptIds, description: "The receipt." } },
          required: ["receiptId"],
          additionalProperties: false,
        },
      },
      isAvailable: () => receiptIds.length > 0,
      run: async (args) => {
        const id = String(args.receiptId);
        setReceiptId(id);
        // The agent reads what the person now sees in the drawer.
        const receipt = await getJson<ReceiptDocument>(fillPath(RUN_PATHS.receipt, { projectId, runId, receiptId: id }));
        return { id, text: readableMarkdown(receipt.markdown) };
      },
    }),
    [receiptIds.join("|"), projectId, runId],
  );

  useAction(
    () => ({
      descriptor: {
        key: "run.diff",
        kind: ACTION_KINDS.navigate,
        description: "Show what the open run changed on its branch since it started.",
        arguments: { type: "object", properties: {}, required: [], additionalProperties: false },
      },
      isAvailable: () => run.data !== undefined,
      run: async () => {
        setChangesShown(true);
        show(SECTIONS.changes);
        const read = await getJson<RunDiffResponse>(fillPath(RUN_PATHS.diff, { projectId, runId }));
        if (read.diff === null) return { problem: read.problem };
        // The agent gets the summary and the start of the patch; the person sees all of it on the page.
        return { branch: read.diff.branch, base: read.diff.base, stat: read.diff.stat, patch: read.diff.patch.slice(0, AGENT_PATCH_CHARS), cut: read.diff.truncated || read.diff.patch.length > AGENT_PATCH_CHARS };
      },
    }),
    [run.data !== undefined, projectId, runId],
  );
  const data = run.data;
  const sectionLabels: Readonly<Record<RunSection, string>> = {
    [SECTIONS.items]: t("sections.items"),
    [SECTIONS.timeline]: t("tabs.timeline"),
    [SECTIONS.decisions]: t("tabs.decisions"),
    [SECTIONS.receipts]: t("sections.receipts"),
    [SECTIONS.changes]: t("sections.changes"),
    [SECTIONS.log]: t("sections.log"),
  };

  return (
    <QueryState isPending={run.isPending} error={run.error} hasData={run.data !== undefined} onRetry={() => void run.refetch()}>
      {data !== undefined && (
        <Stack gap="lg">
          <PageHeading
            name={data.title}
            trail={trail}
            status={
              <Badge variant="light" color={RUN_STATE_COLORS[data.state]} style={{ flex: "none" }}>
                {t(`state.${data.state}`)}
              </Badge>
            }
          />
          <RunMeta run={data} pace={pace} />
          <PageAction label={t("floor.open")} icon={<IconCube size={16} />} onClick={() => void navigate(floorPath)} />
          <RunHero run={data} pace={pace} />
          <RunActions run={data} projectId={projectId} />
          <ViewSwitch label={data.title} value={section} onChange={show} options={Object.values(SECTIONS).map((value) => ({ value, label: sectionLabels[value], icon: SECTION_ICONS[value] }))} />
          {section === SECTIONS.items && <ItemCards run={data} pace={pace} onOpen={setReceiptId} />}
          {section === SECTIONS.timeline && (
            <Stack gap="md">
              <ReceiptImage projectId={projectId} runId={runId} path={TIMELINE_IMAGE} alt={t("tabs.timeline")} />
              <Moments run={data} events={events} empty={t("noMoments")} />
            </Stack>
          )}
          {section === SECTIONS.decisions && <Moments run={data} events={events.filter((event) => DECISION_KINDS.has(event.kind))} empty={t("noDecisions")} />}
          {section === SECTIONS.receipts && (
            <SimpleGrid cols={{ base: 1, md: 2 }} spacing="md">
              <Section title={t("sections.receipts")}>
                {data.receipts.length === 0 && <Text c="dimmed">{t("none")}</Text>}
                {data.receipts.map((receipt) => (
                  <Button key={receipt.id} variant="subtle" size="xs" justify="flex-start" onClick={() => { setReceiptId(receipt.id); }}>
                    {receipt.id}
                  </Button>
                ))}
              </Section>
              <Section title={t("sections.evidence")}>
                {data.evidence.length === 0 && <Text c="dimmed">{t("none")}</Text>}
                {data.evidence.map((item) => (
                  <Text key={item.id} size="sm" ff="monospace" dir="ltr">
                    {item.path}
                  </Text>
                ))}
              </Section>
            </SimpleGrid>
          )}
          {section === SECTIONS.changes && (
            <Section title={t("sections.changes")}>
              <Changes projectId={projectId} runId={runId} shown={changesShown} onShow={() => { setChangesShown(true); }} />
            </Section>
          )}
          {section === SECTIONS.log && (
            <>
              <Section title={t("sections.snags")}>
                {(data.snags?.entries.length ?? 0) === 0 && <Text c="dimmed">{t("none")}</Text>}
                {withKeys(data.snags?.entries ?? [], (entry) => entry.text).map(({ key, item }) => (
                  <Text key={key} size="sm">
                    {item.text}
                  </Text>
                ))}
              </Section>
              <Section title={t("sections.log")}>
                <ScrollArea.Autosize mah={480}>
                  <Code block dir="ltr" style={{ whiteSpace: "pre-wrap" }}>
                    {(data.shiftLog?.lines ?? []).join("\n")}
                  </Code>
                </ScrollArea.Autosize>
              </Section>
            </>
          )}
          <ReceiptDrawer projectId={projectId} runId={runId} receiptId={receiptId} onClose={() => { setReceiptId(null); }} />
        </Stack>
      )}
    </QueryState>
  );
};
