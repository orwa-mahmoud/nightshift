import type { Plan, PlanLack } from "@contracts/plans";
import { PLAN_LACKS } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack, Text } from "@mantine/core";
import { Dialog } from "@shared/ui/Dialog";
import { LineCard } from "@shared/ui/LineCard";
import { IconAlertCircle, IconBulb, IconCircleDashed } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { AgentChecks, useAgentChecks } from "./AgentChecks";
import { EVERY_PARTS, type EveryPart } from "@shared/team/every-parts";
import type { CardPart } from "./PlanItemCard";

/** Where a click on what is missing leads: an item's part, who works it, or a line that holds for every item. */
export type PlanPart = { readonly item: number; readonly part: CardPart } | { readonly every: EveryPart };

/** The part of an item a click on each kind opens. */
const PART_OF = { [PLAN_LACKS.evidence]: "evidence", [PLAN_LACKS.missing]: "what", [PLAN_LACKS.later]: "what" } as const;
/** What makes the work go wrong, rather than harder to judge. */
const GRAVE: ReadonlySet<PlanLack["kind"]> = new Set([PLAN_LACKS.missing, PLAN_LACKS.later]);
const isGrave = (lack: PlanLack): boolean => GRAVE.has(lack.kind);

/** What each kind of lack is called and says, in the person's words. */
const useLackWords = () => {
  const { t } = useTranslation(NAMESPACES.plans);
  return {
    said: (lack: PlanLack): string => (lack.waitsFor === undefined ? t(`lacks.${lack.kind}`) : t(`lacks.${lack.kind}`, { item: lack.items[0], other: lack.waitsFor })),
    /** Its short name, for a kind whose words are an explanation. */
    heading: (lack: PlanLack): string | undefined => (lack.kind === PLAN_LACKS.evidence ? t("lacks.evidenceHeading") : undefined),
  };
};

const LackMark = ({ grave }: Readonly<{ grave: boolean }>) =>
  grave ? <IconAlertCircle size={18} color="var(--mantine-color-orange-text)" style={{ flex: "none", marginTop: 2 }} aria-hidden /> : <IconCircleDashed size={18} color="var(--mantine-color-dimmed)" style={{ flex: "none", marginTop: 2 }} aria-hidden />;

/** What the plan is said to lack about one item, on the item itself. */
export const ItemLacks = ({ lacks }: Readonly<{ lacks: readonly PlanLack[] }>) => {
  const words = useLackWords();
  if (lacks.length === 0) return null;
  return (
    <Stack gap={4} data-testid="item-lacks">
      {lacks.map((lack) => (
        <Group key={`${lack.kind}-${String(lack.waitsFor ?? "")}`} gap="xs" wrap="nowrap" align="flex-start">
          <LackMark grave={isGrave(lack)} />
          <Text size="sm">{words.heading(lack) ?? words.said(lack)}</Text>
        </Group>
      ))}
    </Stack>
  );
};

const Row = ({ grave, heading, text, items, onPick, action }: Readonly<{ grave: boolean; /** What is missing, on a line above its explanation. */ heading?: string; text: string; items: readonly number[]; onPick: (item: number | null) => void; action?: string }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  return (
    <Group gap="sm" wrap="nowrap" align="flex-start" data-testid="plan-lack">
      <LackMark grave={grave} />
      <div style={{ flex: 1, minWidth: 0 }}>
        {heading !== undefined && (
          <Text size="sm" fw={600}>
            {heading}
          </Text>
        )}
        <Text size="sm" {...(heading === undefined ? {} : { c: "dimmed" })}>
          {text}
        </Text>
      </div>
      <Group gap={4} justify="flex-end" style={{ maxWidth: "50%" }}>
        {action !== undefined && (
          <Button size="compact-xs" variant="light" onClick={() => { onPick(null); }}>
            {action}
          </Button>
        )}
        {items.map((item) => (
          <Button key={item} size="compact-xs" variant="light" onClick={() => { onPick(item); }}>
            {t("lacks.item", { item })}
          </Button>
        ))}
      </Group>
    </Group>
  );
};

/**
 * What the plan could still say, as a low line that counts it and opens the list, each entry with the
 * click that opens where it is written. It is a list to read: the plan starts with all of it there.
 */
export const PlanLacks = ({ projectId, plan, onPick }: Readonly<{ projectId: string; plan: Plan; onPick: (place: PlanPart) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const words = useLackWords();
  const [opened, setOpened] = useState(false);
  const agents = useAgentChecks(projectId, plan).filter((check) => check.unsure || check.asksIn !== null).length;
  const count = plan.lacks.length + agents;
  if (plan.items.length === 0 || count === 0) return null;
  const grave = plan.lacks.find(isGrave);
  const title = t("lacks.label");
  const pick = (place: PlanPart) => {
    setOpened(false);
    onPick(place);
  };
  return (
    <>
      <LineCard icon={grave === undefined ? IconBulb : IconAlertCircle} {...(grave === undefined ? {} : { color: "var(--mantine-color-orange-text)" })} title={title} action={tCommon("actions.open")} about={title} onOpen={() => { setOpened(true); }} data-testid="plan-lacks-line">
        <Text size="sm" c="dimmed">{[t("lacks.count", { count }), ...(grave === undefined ? [] : [words.said(grave)])].join(" · ")}</Text>
      </LineCard>
      <Dialog opened={opened} onClose={() => { setOpened(false); }} title={title} size="xl">
        <Stack gap="xs" data-testid="plan-lacks">
          <AgentChecks projectId={projectId} plan={plan} />
          {plan.lacks.map((lack) => {
            const heading = words.heading(lack);
            return (
              <Row
                key={`${lack.kind}-${lack.items.join("-")}-${String(lack.waitsFor ?? "")}`}
                grave={isGrave(lack)}
                {...(heading === undefined ? {} : { heading })}
                text={words.said(lack)}
                items={lack.items}
                {...(lack.kind === PLAN_LACKS.gates ? { action: t("lacks.addGates") } : {})}
                onPick={(item) => { pick(lack.kind === PLAN_LACKS.gates || item === null ? { every: EVERY_PARTS.gates } : { item, part: PART_OF[lack.kind] }); }}
              />
            );
          })}
          <Text size="xs" c="dimmed">
            {t("lacks.note")}
          </Text>
        </Stack>
      </Dialog>
    </>
  );
};
