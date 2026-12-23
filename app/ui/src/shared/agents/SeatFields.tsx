import { NAMESPACES } from "@core/constants";
import { Anchor, Select, type SelectProps, Stack, Text } from "@mantine/core";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { seatOf } from "@contracts/agents";
import { useClearButton } from "../ui/use-clear-button";
import { ModelFlag } from "./ModelFlag";
import { AGENTS_PAGE_PATHS } from "./paths";
import { EFFORT_GAPS, type EffortGap } from "./use-efforts";
import { AGENT_FLAGS, MODEL_GAPS, type ModelGap, type SeatOffer, type SeatParts, seatOfParts } from "./use-seat-offer";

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

/** What a list of agents says while it offers none: they are being asked, could not be read, or none can do this and where to set one up. */
export const NoAgentWords = ({ reading, unread }: Readonly<{ reading: boolean; unread: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  if (unread) return t("seat.unread");
  return reading ? t("seat.reading") : <WithAgentsPage host={undefined}>{t("seat.noAgent")}</WithAgentsPage>;
};

/** Why there is no model of `host`, called `agent`, to pick, and where one is added. */
export const ModelGapWords = ({ gap, host, agent }: Readonly<{ gap: ModelGap; host: string | undefined; agent: string }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const said = t(`seat.model.${gap}`, { agent });
  return gap === MODEL_GAPS.unlisted ? <WithAgentsPage host={host}>{said}</WithAgentsPage> : said;
};

/** Why the seat of `host`, called `agent`, has no effort to pick, and where its agent's efforts are added. */
export const EffortGapWords = ({ gap, host, agent }: Readonly<{ gap: EffortGap; host: string | undefined; agent: string }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const said = t(`seat.effort.${gap}`, { agent });
  return gap === EFFORT_GAPS.unlisted ? <WithAgentsPage host={host}>{said}</WithAgentsPage> : said;
};

/** What needs saying about a value that is saved and no longer offered. */
const Flag = ({ children }: Readonly<{ children: ReactNode }>) => (
  <Text size="xs" c="orange" role="status">
    {children}
  </Text>
);

const useSearchable = () => {
  const { t } = useTranslation();
  return { searchable: true, nothingFoundMessage: t("states.noMatch") } as const;
};

/** The agent a seat names: one line for each agent and connection that can do its work. `empty` says what no choice means and leaves once there is one, `cannot` what to do where the chosen one cannot do this work. */
export const AgentSelect = ({ offer, onChange, empty, cannot, ...field }: SeatFieldProps & Readonly<{ empty: string; cannot: string }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const search = useSearchable();
  const clearButtonProps = useClearButton(field);
  const whileEmpty = offer.picked === null ? empty : undefined;
  const description = offer.unread || offer.agents.length === 0 ? <NoAgentWords reading={offer.reading} unread={offer.unread} /> : whileEmpty;
  return (
    <Stack gap={4}>
      <Select {...field} {...search} description={description} error={offer.agentFlag === AGENT_FLAGS.cannot ? cannot : undefined} data={offer.agents} value={offer.picked} onChange={(host) => { onChange(offer.withAgent(host ?? "")); }} clearable clearButtonProps={clearButtonProps} />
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
  const clearButtonProps = useClearButton(field);
  const { seat, modelGap, title } = offer;
  return (
    <Stack gap={4}>
      <Select
        {...field}
        {...search}
        placeholder={placeholder ?? (modelGap === null ? t("seat.model.default") : undefined)}
        description={modelGap === null ? undefined : <ModelGapWords gap={modelGap} host={seatOf(seat.host)?.host} agent={title} />}
        data={offer.models}
        value={seat.model === "" ? null : seat.model}
        onChange={(model) => { onChange(offer.withModel(model ?? "")); }}
        disabled={field.disabled === true || offer.models.length === 0}
        clearable
        clearButtonProps={clearButtonProps}
      />
      <ModelFlag seat={seat.model === "" ? null : seatOfParts(seat)} />
    </Stack>
  );
};

/** The effort a seat names, from those its model takes. */
export const EffortSelect = ({ offer, onChange, placeholder, ...field }: SeatFieldProps) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const clearButtonProps = useClearButton(field);
  const { seat, effortGap, title } = offer;
  const description = (): ReactNode => {
    if (offer.picked === null) return t("seat.model.agentFirst");
    return effortGap === null ? undefined : <EffortGapWords gap={effortGap} host={seatOf(seat.host)?.host} agent={title} />;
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
        clearButtonProps={clearButtonProps}
      />
      {offer.effortGone && <Flag>{t("seat.effort.gone", { effort: seat.effort })}</Flag>}
    </Stack>
  );
};
