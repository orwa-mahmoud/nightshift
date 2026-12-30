import { NAMESPACES } from "@core/constants";
import { InlineText } from "@shared/markdown/InlineText";
import { Stack, Text, UnstyledButton } from "@mantine/core";
import { useFormat } from "@shared/format";
import { useCallback, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { useHelperName } from "../HelperLine";
import type { FloorPick } from "./floor-scene";
import { type FloorGlance as Glance, glanceOf } from "./glance";
import type { FloorState, FloorStation, FloorWorker } from "./replay";
import { COORDINATOR, roleKey } from "./replay";

/** The words for who a worker is: the coordinator, or a agent's role with its number. */
export const useWorkerName = () => {
  const { t } = useTranslation(NAMESPACES.shifts);
  return useCallback((worker: Pick<FloorWorker, "role" | "number">) => t(`floor.roles.${roleKey(worker.role, worker.number)}`, { lane: worker.number ?? "" }), [t]);
};

type StationList = Exclude<keyof Glance, "workers" | "active" | "decisions">;

const Section = ({ name, children }: Readonly<{ name: keyof Glance; children: ReactNode }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  return (
    <Stack gap={2} data-testid={`floor-glance-${name}`}>
      <Text size="xs" fw={600} c="dimmed" tt="uppercase">
        {t(`floor.glance.${name}`)}
      </Text>
      {children}
    </Stack>
  );
};

const Row = ({ label, detail, onClick }: Readonly<{ label: string; detail: string; onClick: () => void }>) => (
  <UnstyledButton onClick={onClick} data-testid="floor-glance-row">
    {/* Titles come from records: read as Markdown, and a long one kept to three lines. */}
    <Text size="xs" lineClamp={3}>
      <InlineText text={detail === "" ? label : `${label} · ${detail}`} />
    </Text>
  </UnstyledButton>
);

/**
 * The floor at the moment shown, as lists: who works on what, what waits on another item or on the
 * owner, what is in review or came back, what failed or was tried again, and what finished. Every
 * entry opens its record. It reads only the floor's state, so it never runs ahead of the timeline.
 */
export const FloorGlance = ({
  state,
  seatedAt,
  subagents,
  agentOf,
  decisionTitle,
  onPick,
}: Readonly<{ state: FloorState; /** The item whose desk the coordinator sits at; null at its own. */ seatedAt: string | null; /** How many subagents work at this moment that no record names. */ subagents: number; /** The agent and model a worker is; null when the records do not say. */ agentOf: (worker: FloorWorker) => string | null; decisionTitle: (decisionId: string) => string; onPick: (pick: FloorPick) => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const workerName = useWorkerName();
  const helperName = useHelperName();
  const glance = glanceOf(state, seatedAt);
  const helpersWork = glance.workers.some((worker) => worker.role !== COORDINATOR);
  /** Where a worker is: its item, or, for the coordinator with none, between items or waiting on its agents. */
  const placeOf = (worker: FloorWorker) => {
    if (worker.helper !== undefined && worker.itemId === null) return t("helper.itemUnknown");
    if (worker.itemId !== null || worker.role !== COORDINATOR) return itemName(worker.itemId);
    return helpersWork ? t("floor.waitingOnAgents") : t("floor.betweenItems");
  };
  const byId = new Map(state.stations.map((station) => [station.itemId, station]));
  const numberOf = (itemId: string) => byId.get(itemId)?.number ?? itemId;
  const itemName = (itemId: string | null) => (itemId === null ? t("floor.noItem") : t("floor.item", { number: numberOf(itemId) }));
  /** When the records last spoke of an item: a long silence shows as a long silence, never as progress. */
  const lastRecord = (itemId: string) => {
    const since = byId.get(itemId)?.since ?? null;
    return since === null ? t("floor.noRecord") : t("floor.lastRecord", { time: format.time(since) });
  };
  const stations = (name: StationList, detail: (station: FloorStation) => string = (station) => station.title) =>
    glance[name].length === 0 ? null : (
      <Section name={name}>
        {glance[name].map((station) => (
          <Row key={station.itemId} label={itemName(station.itemId)} detail={detail(station)} onClick={() => { onPick({ kind: "station", itemId: station.itemId }); }} />
        ))}
      </Section>
    );
  const tries = (station: FloorStation) => t("floor.tries", { count: station.tries });
  const empty = subagents === 0 && Object.values(glance).every((list: readonly unknown[]) => list.length === 0);

  return (
    <Stack gap="xs" data-testid="floor-glance">
      {empty && (
        <Text size="xs" c="dimmed">
          {t("floor.glance.nothing")}
        </Text>
      )}
      {(glance.workers.length > 0 || subagents > 0) && (
        <Section name="workers">
          <Text size="xs" c="dimmed">
            {t("floor.atOnce", { count: glance.active.length })}
          </Text>
          {glance.workers.map((worker) => (
            <Row
              key={worker.id}
              label={`${workerName(worker)} · ${placeOf(worker)}`}
              detail={[worker.helper === undefined ? agentOf(worker) : helperName(worker.helper), worker.helper?.task ?? (worker.itemId === null ? null : lastRecord(worker.itemId))].filter((part) => part !== null).join(" · ")}
              onClick={() => { onPick({ kind: "worker", workerId: worker.id }); }}
            />
          ))}
          {subagents > 0 && <Text size="xs">{t("atWork.subagents", { count: subagents })}</Text>}
        </Section>
      )}
      {stations("blocked", (station) => t("floor.waitsOn", { items: format.names(station.waitingOn.map(itemName)) }))}
      {stations("review")}
      {stations("returned", (station) => t("floor.returns", { count: station.returns }))}
      {glance.decisions.length > 0 && (
        <Section name="decisions">
          {glance.decisions.map((decision) => (
            <Row key={decision.decisionId} label={decisionTitle(decision.decisionId)} detail={itemName(decision.itemId)} onClick={() => { onPick({ kind: "decision", decisionId: decision.decisionId }); }} />
          ))}
        </Section>
      )}
      {stations("failed", tries)}
      {stations("retried", tries)}
      {stations("finished")}
    </Stack>
  );
};
