import { NAMESPACES } from "@core/constants";
import { Anchor, Select, type SelectProps, Stack, Text } from "@mantine/core";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { seatOf } from "@contracts/agents";
import { ModelFlag } from "./ModelFlag";
import { AGENTS_PAGE_PATHS } from "./paths";
import { EFFORT_GAPS } from "./use-efforts";
import { AGENT_FLAGS, MODEL_GAPS, type SeatOffer, type SeatParts, seatOfParts } from "./use-seat-offer";

type SeatFieldProps = Readonly<{
  offer: SeatOffer;
  onChange: (seat: SeatParts) => void;
}> &
  Pick<SelectProps, "label" | "aria-label" | "size" | "w" | "disabled" | "placeholder">;

/** Words with the way to the page where an agent, its models or their efforts are added. */
const WithAgentsPage = ({ host, children }: Readonly<{ host: string | undefined; children: ReactNode }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  return (
    <>
      {children}{" "}
      <Anchor inherit component={Link} to={host === undefined ? AGENTS_PAGE_PATHS.all : AGENTS_PAGE_PATHS.one(host)}>
        {t("seat.openAgents")}
      </Anchor>
    </>
  );
};

/** What needs saying about a value that is saved and no longer offered. */
const Flag = ({ children }: Readonly<{ children: ReactNode }>) => (
  <Text size="xs" c="orange" role="status">
    {children}
  </Text>
);

const useSearchable = () => {
  const { t } = useTranslation();
  return { searchable: true, selectFirstOptionOnChange: true, nothingFoundMessage: t("states.noMatch") } as const;
};

/** The agent a seat names: one line for each agent and connection that can do its work. `empty` says what no choice means, `cannot` what to do where the chosen one cannot do this work. */
export const AgentSelect = ({ offer, onChange, empty, cannot, ...field }: SeatFieldProps & Readonly<{ empty: string; cannot: string }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const search = useSearchable();
  const description = (): ReactNode => {
    if (offer.unread) return t("seat.unread");
    if (offer.agents.length > 0) return empty;
    return offer.reading ? t("seat.reading") : <WithAgentsPage host={undefined}>{t("seat.noAgent")}</WithAgentsPage>;
  };
  return (
    <Stack gap={4}>
      <Select {...field} {...search} description={description()} error={offer.agentFlag === AGENT_FLAGS.cannot ? cannot : undefined} data={offer.agents} value={offer.picked} onChange={(host) => { onChange(offer.withAgent(host ?? "")); }} clearable />
      {offer.agentFlag === AGENT_FLAGS.gone && (
        <Flag>
          <WithAgentsPage host={undefined}>{t("seat.gone", { agent: offer.title })}</WithAgentsPage>
        </Flag>
      )}
    </Stack>
  );
};

/** The model a seat names, from those its agent lists. */
export const ModelSelect = ({ offer, onChange, placeholder, ...field }: SeatFieldProps) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const search = useSearchable();
  const { seat, modelGap, title } = offer;
  const description = (): ReactNode => {
    if (modelGap === null) return undefined;
    const said = t(`seat.model.${modelGap}`, { agent: title });
    return modelGap === MODEL_GAPS.unlisted ? <WithAgentsPage host={seatOf(seat.host)?.host}>{said}</WithAgentsPage> : said;
  };
  return (
    <Stack gap={4}>
      <Select
        {...field}
        {...search}
        placeholder={placeholder ?? (modelGap === null ? t("seat.model.default") : undefined)}
        description={description()}
        data={offer.models}
        value={seat.model === "" ? null : seat.model}
        onChange={(model) => { onChange(offer.withModel(model ?? "")); }}
        disabled={field.disabled === true || offer.models.length === 0}
        clearable
      />
      <ModelFlag seat={seat.model === "" ? null : seatOfParts(seat)} />
    </Stack>
  );
};

/** The effort a seat names, from those its model takes. */
export const EffortSelect = ({ offer, onChange, placeholder, ...field }: SeatFieldProps) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const { seat, effortGap, title } = offer;
  const description = (): ReactNode => {
    if (offer.picked === null) return t("seat.model.agentFirst");
    if (effortGap === null) return undefined;
    const said = t(`seat.effort.${effortGap}`, { agent: title });
    return effortGap === EFFORT_GAPS.unlisted ? <WithAgentsPage host={seatOf(seat.host)?.host}>{said}</WithAgentsPage> : said;
  };
  return (
    <Stack gap={4}>
      <Select
        {...field}
        placeholder={placeholder ?? (offer.picked !== null && effortGap === null ? t("seat.effort.default") : undefined)}
        description={description()}
        data={offer.efforts}
        value={seat.effort === "" ? null : seat.effort}
        onChange={(effort) => { onChange({ ...seat, effort: effort ?? "" }); }}
        disabled={field.disabled === true || offer.efforts.length === 0}
        clearable
      />
      {offer.effortGone && <Flag>{t("seat.effort.gone", { effort: seat.effort })}</Flag>}
    </Stack>
  );
};
