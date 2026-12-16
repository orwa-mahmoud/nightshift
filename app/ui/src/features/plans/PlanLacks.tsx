import type { Plan, PlanLack } from "@contracts/plans";
import { PLAN_LACKS } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack, Text } from "@mantine/core";
import { AGENT_STANDINGS, standingOf } from "@shared/agents/use-agents";
import { Section } from "@shared/ui/Section";
import { IconAlertCircle, IconCircleDashed } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { AgentChecks, useAgentChecks } from "./AgentChecks";
import type { ItemPart } from "./ItemEditor";

/** Where a click on what is missing leads: an item's part, who works it, or the gates. */
export type PlanPlace = { readonly item: number; readonly part: ItemPart | "roles" } | { readonly gates: true };

/** The part of an item a click on each kind opens. */
const PART_OF = { [PLAN_LACKS.verify]: "verify", [PLAN_LACKS.evidence]: "evidence", [PLAN_LACKS.missing]: "what", [PLAN_LACKS.later]: "what" } as const;
/** What makes the work go wrong, rather than harder to judge. */
const GRAVE: readonly PlanLack["kind"][] = [PLAN_LACKS.missing, PLAN_LACKS.later];

const Row = ({ grave, text, items, onPick, action }: Readonly<{ grave: boolean; text: string; items: readonly number[]; onPick: (item: number | null) => void; action?: string }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  return (
    <Group gap="sm" wrap="nowrap" align="flex-start" data-testid="plan-lack">
      {grave ? <IconAlertCircle size={18} color="var(--mantine-color-orange-text)" style={{ flex: "none", marginTop: 2 }} aria-hidden /> : <IconCircleDashed size={18} color="var(--mantine-color-dimmed)" style={{ flex: "none", marginTop: 2 }} aria-hidden />}
      <Text size="sm" style={{ flex: 1, minWidth: 0 }}>
        {text}
      </Text>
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
 * What the plan lacks, each with the click that opens where it is written. It is a list to read:
 * the plan starts with all of it there.
 */
export const PlanLacks = ({ plan, onPick }: Readonly<{ plan: Plan; onPick: (place: PlanPlace) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const unsure = useAgentChecks(plan).some(({ agent }) => standingOf(agent) !== AGENT_STANDINGS.ready || agent.lastTry !== null);
  if (plan.items.length === 0 || (plan.lacks.length === 0 && !unsure)) return null;
  const said = (lack: PlanLack): string => {
    if (lack.waitsFor === undefined) return t(`lacks.${lack.kind}`);
    return t(`lacks.${lack.kind}`, { item: lack.items[0], other: lack.waitsFor });
  };
  return (
    <Section title={t("lacks.label")}>
      <Stack gap="xs" data-testid="plan-lacks">
        <AgentChecks plan={plan} />
        {plan.lacks.map((lack) => (
          <Row
            key={`${lack.kind}-${lack.items.join("-")}-${String(lack.waitsFor ?? "")}`}
            grave={GRAVE.includes(lack.kind)}
            text={said(lack)}
            items={lack.items}
            {...(lack.kind === PLAN_LACKS.gates ? { action: t("lacks.addGates") } : {})}
            onPick={(item) => { onPick(lack.kind === PLAN_LACKS.gates || item === null ? { gates: true } : { item, part: PART_OF[lack.kind] }); }}
          />
        ))}
        <Text size="xs" c="dimmed">
          {t("lacks.note")}
        </Text>
      </Stack>
    </Section>
  );
};
