import type { Plan, PlanLack } from "@contracts/plans";
import { PLAN_LACKS } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack, Text } from "@mantine/core";
import { Section } from "@shared/ui/Section";
import { IconAlertCircle, IconCircleDashed } from "@tabler/icons-react";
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

const Row = ({ grave, heading, text, items, onPick, action }: Readonly<{ grave: boolean; /** What is missing, on a line above its explanation. */ heading?: string; text: string; items: readonly number[]; onPick: (item: number | null) => void; action?: string }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  return (
    <Group gap="sm" wrap="nowrap" align="flex-start" data-testid="plan-lack">
      {grave ? <IconAlertCircle size={18} color="var(--mantine-color-orange-text)" style={{ flex: "none", marginTop: 2 }} aria-hidden /> : <IconCircleDashed size={18} color="var(--mantine-color-dimmed)" style={{ flex: "none", marginTop: 2 }} aria-hidden />}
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
 * What the plan could still say, each with the click that opens where it is written. It is a list to read:
 * the plan starts with all of it there.
 */
export const PlanLacks = ({ projectId, plan, onPick }: Readonly<{ projectId: string; plan: Plan; onPick: (place: PlanPart) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const unsure = useAgentChecks(projectId, plan).some((check) => check.unsure || check.asksIn !== null);
  if (plan.items.length === 0 || (plan.lacks.length === 0 && !unsure)) return null;
  const said = (lack: PlanLack): string => {
    if (lack.waitsFor === undefined) return t(`lacks.${lack.kind}`);
    return t(`lacks.${lack.kind}`, { item: lack.items[0], other: lack.waitsFor });
  };
  const headings: Partial<Record<PlanLack["kind"], string>> = { [PLAN_LACKS.evidence]: t("lacks.evidenceHeading") };
  const headed = (lack: PlanLack) => { const heading = headings[lack.kind]; return heading === undefined ? {} : { heading }; };
  return (
    <Section title={t("lacks.label")}>
      <Stack gap="xs" data-testid="plan-lacks">
        <AgentChecks projectId={projectId} plan={plan} />
        {plan.lacks.map((lack) => (
          <Row
            key={`${lack.kind}-${lack.items.join("-")}-${String(lack.waitsFor ?? "")}`}
            grave={GRAVE.has(lack.kind)}
            {...headed(lack)}
            text={said(lack)}
            items={lack.items}
            {...(lack.kind === PLAN_LACKS.gates ? { action: t("lacks.addGates") } : {})}
            onPick={(item) => { onPick(lack.kind === PLAN_LACKS.gates || item === null ? { every: EVERY_PARTS.gates } : { item, part: PART_OF[lack.kind] }); }}
          />
        ))}
        <Text size="xs" c="dimmed">
          {t("lacks.note")}
        </Text>
      </Stack>
    </Section>
  );
};
