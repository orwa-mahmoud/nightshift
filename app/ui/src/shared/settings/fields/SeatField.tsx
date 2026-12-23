import { NAMESPACES } from "@core/constants";
import { Group } from "@mantine/core";
import { AgentSelect, EffortSelect, ModelSelect } from "@shared/agents/SeatFields";
import { type SeatParts, seatOfParts, useSeatOffer } from "@shared/agents/use-seat-offer";
import { useSeatName } from "@shared/agents/use-seat-name";
import { useTranslation } from "react-i18next";
import { useRuleWords } from "../rule-words";
import type { FieldProps } from "./field";
import { ListLines } from "./ListLines";
import { partsIn, roleOf, seatsIn } from "./seat-parts";

const NO_SEAT: SeatParts = { host: "", model: "", effort: "" };
const FIELD_WIDTH = 170;

interface SeatProps {
  readonly projectId: string;
  /** The setting the seat is for. */
  readonly name: string;
  readonly seat: SeatParts;
  /** What the seat is called, for a screen reader. */
  readonly label: string;
  /** What no agent means, said while there is none. */
  readonly empty: string;
  /** Whether an agent's other connections can be picked too. */
  readonly connections: boolean;
  /** The agents the project added that can take the seat. */
  readonly added: readonly string[];
  readonly disabled: boolean;
  readonly onChange: (seat: SeatParts) => void;
}

const useOffer = ({ projectId, name, seat, connections, added }: Pick<SeatProps, "projectId" | "name" | "seat" | "connections" | "added">) => {
  const role = roleOf(name);
  return useSeatOffer(seat, { use: "shift", projectId, connections, added, ...(role === undefined ? {} : { role }) });
};

/** The agent of a seat, then a model it has, then an effort that model takes. One the project added has neither. */
const OneSeat = ({ projectId, name, seat, label, empty, connections, added, disabled, onChange }: SeatProps) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const offer = useOffer({ projectId, name, seat, connections, added });
  const field = { offer, onChange, size: "xs", w: FIELD_WIDTH, disabled } as const;
  return (
    <Group gap="xs" align="flex-start">
      <AgentSelect {...field} label={t("rules.seat.agent")} aria-label={t("rules.seat.agentOf", { name: label })} empty={seat.host === "" ? empty : ""} cannot={t("rules.seat.cannot")} />
      {seat.host !== "" && !offer.isAdded && (
        <>
          <ModelSelect {...field} label={t("rules.seat.model")} aria-label={t("rules.seat.modelOf", { name: label })} />
          <EffortSelect {...field} label={t("rules.seat.effort")} aria-label={t("rules.seat.effortOf", { name: label })} />
        </>
      )}
    </Group>
  );
};

/** The agent, model and effort of one role. */
export const SeatField = ({ projectId, setting, label, disabled, onSave }: FieldProps) => {
  const { emptyOf } = useRuleWords();
  return <OneSeat projectId={projectId} name={setting.name} seat={partsIn(setting.value)} label={label} empty={emptyOf(setting)} connections={false} added={setting.choices} disabled={disabled} onChange={onSave} />;
};

/** Adds a seat to a list by its agent; its model and effort are picked in its own line. */
const AddSeat = ({ projectId, name, label, added, disabled, onAdd }: Readonly<{ projectId: string; name: string; label: string; added: readonly string[]; disabled: boolean; onAdd: (seat: SeatParts) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const offer = useOffer({ projectId, name, seat: NO_SEAT, connections: true, added });
  return <AgentSelect offer={offer} onChange={onAdd} aria-label={t("rules.seat.addTo", { name: label })} placeholder={t("rules.seat.add")} empty="" cannot={t("rules.seat.cannot")} size="xs" w={FIELD_WIDTH} disabled={disabled} />;
};

/** A list of seats, tried in their order: each is changed in its line, and one whose agent is cleared is taken off. */
export const SeatList = ({ projectId, setting, label, disabled, onSave }: FieldProps) => {
  const { emptyOf } = useRuleWords();
  const nameOf = useSeatName(projectId);
  const seats = seatsIn(setting.value);
  const save = (next: readonly SeatParts[]) => { onSave(next.flatMap((seat) => seatOfParts(seat) ?? [])); };
  const said = (seat: SeatParts): string => {
    const named = seatOfParts(seat);
    return named === null ? "" : nameOf(named);
  };
  return (
    <ListLines
      label={label}
      items={seats}
      nameOf={said}
      ordered={setting.ordered}
      empty={emptyOf(setting)}
      disabled={disabled}
      onChange={save}
      renderLine={(seat, index) => <OneSeat projectId={projectId} name={setting.name} seat={seat} label={said(seat)} empty="" connections added={setting.choices} disabled={disabled} onChange={(changed) => { save(seats.map((each, at) => (at === index ? changed : each))); }} />}
    >
      <AddSeat projectId={projectId} name={setting.name} label={label} added={setting.choices} disabled={disabled} onAdd={(seat) => { save([...seats, seat]); }} />
    </ListLines>
  );
};
