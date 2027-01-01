import type { ControlRoom } from "@contracts/control-room";
import { NAMESPACES } from "@core/constants";
import { Stack, Text } from "@mantine/core";
import { Section, SectionLabel } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { IconUsers } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { AgentCard } from "./AgentCard";
import { inOrder } from "./agent-words";
import classes from "./crew.module.css";
import { isInScope, type Scope, SCOPES } from "./groups";
import { ProcessList } from "./ProcessList";
import { useStopping } from "./use-stopping";

/** Every running agent as a card, and what ended agents left running, each with its Stop. */
export const Crew = ({ room, scope }: Readonly<{ room: ControlRoom; scope: Scope }>) => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const { ask, busy, view } = useStopping();
  const agents = inOrder(room.agents.filter((agent) => isInScope(agent, scope)));
  const isOfGone = new Map(room.left.map(({ pid, isLeft }) => [pid, isLeft]));
  return (
    <Stack component="section" gap="sm" aria-label={t("crew.title")} data-testid="crew">
      <SectionLabel>{t("crew.title")}</SectionLabel>
      {view}
      {agents.length === 0 && <StateView state={{ kind: "empty", icon: IconUsers, message: t(room.unlisted ? "unlisted" : "crew.none") }} />}
      <div className={classes.cards}>
        {agents.map((agent) => (
          <AgentCard key={`${String(agent.pid)} ${String(agent.startedAt === null)}`} agent={agent} at={room.at} onStop={ask} busy={busy} />
        ))}
      </div>
      {scope === SCOPES.all && room.left.length > 0 && (
        <Section title={t("left.title")}>
          <Text size="sm" c="dimmed">{t("left.about")}</Text>
          <ProcessList processes={room.left} onStop={ask} busy={busy} noteOf={({ pid }) => t(isOfGone.get(pid) === true ? "left.gone" : "left.unknown")} />
        </Section>
      )}
    </Stack>
  );
};
