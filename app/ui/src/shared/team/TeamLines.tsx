import { COMMIT_POLICIES, PLAN_PLACES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Text } from "@mantine/core";
import { AddParts, ItemLine } from "@shared/items/ItemLine";
import parts from "@shared/items/item-parts.module.css";
import { useLimitWords } from "@shared/records/use-limit-words";
import { type Icon, IconArrowsExchange, IconHammer, IconRoute, IconUserCheck, IconUsersGroup } from "@tabler/icons-react";
import type { ReactNode, Ref } from "react";
import { useTranslation } from "react-i18next";
import { Agents, Beside } from "./Agents";
import { AssignmentRow } from "./AssignmentRow";
import { BuildersFields } from "./BuildersFields";
import { useListInHand } from "./context";
import { EVERY_PARTS, type EveryPart } from "./every-parts";
import { Fallbacks, numbered } from "./Fallbacks";
import { reviewersOf } from "./lines";
import { Reviewers } from "./Reviewers";

const COORDINATOR = { place: PLAN_PLACES.coordinator } as const;
const BUILDER = { place: PLAN_PLACES.builder, item: null } as const;

/** One line that a list may leave out: a button adds it while nothing says it. */
export interface OptionalLine {
  readonly part: EveryPart;
  readonly icon: Icon;
  readonly label: string;
  /** Whether the list says it now. */
  readonly said: boolean;
  readonly says: ReactNode;
  /** What changes it, under the line while it is open. */
  readonly fields: ReactNode;
}

/**
 * Who works a list, once for every item: who runs it, how many Builders help and who builds, reviews
 * and takes over, each a line that opens its fields where it stands. A list that can only be read has
 * the same lines without them.
 */
export const TeamLines = ({ about, coordinatorSays, opened, onOpen, more = [], readOnly = false, ref }: Readonly<{
  /** What the lines belong to, for who hears a button alone. */
  about: string;
  /** What a Coordinator chosen here does, under its fields. */
  coordinatorSays: string;
  opened: EveryPart | null;
  onOpen: (part: EveryPart | null) => void;
  /** Lines the list has beside those of its agents. */
  more?: readonly OptionalLine[];
  readOnly?: boolean;
  ref?: Ref<HTMLDivElement>;
}>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const limitWords = useLimitWords();
  const { plan } = useListInHand();
  const { builders, onlyDirects, commits } = plan.team;
  const { roles } = plan;
  const reviewers = reviewersOf(plan, null);
  const rounds = limitWords(roles.reviewRounds);
  const on = (part: EveryPart) => ({ about, part, opened: opened === part, ...(readOnly ? {} : { onOpen: (open: boolean) => { onOpen(open ? part : null); } }) });
  const buildersSay = (): string => {
    if (builders === null) return t("team.builders.contract");
    return builders.atOnce === 0 ? t("team.builders.none") : t("team.builders.upTo", { number: builders.atOnce });
  };
  const optional: readonly OptionalLine[] = [
    {
      part: EVERY_PARTS.builder,
      icon: IconHammer,
      label: t("team.every.builder"),
      said: roles.builder !== null,
      says: <Agents lines={[BUILDER]} />,
      fields: <AssignmentRow line={BUILDER} openAsk={1} />,
    },
    {
      part: EVERY_PARTS.reviewers,
      icon: IconUserCheck,
      label: t("reviewers.label"),
      said: reviewers.length > 0 || roles.review.length > 0,
      says: (
        <>
          <Agents lines={numbered(reviewers.length === 0 ? [null] : reviewers).map(({ entry }) => ({ place: PLAN_PLACES.reviewer, item: null, entry }) as const)} />
          {rounds !== "" && <Beside>{rounds}</Beside>}
        </>
      ),
      fields: (
        <>
          <Reviewers item={null} {...(reviewers.length < 2 ? { openAsk: 1 } : {})} />
          <Text size="xs" c="dimmed">{t("team.review.says")}</Text>
        </>
      ),
    },
    {
      part: EVERY_PARTS.fallback,
      icon: IconArrowsExchange,
      label: t("fallback"),
      said: roles.fallback.length > 0,
      says: <Agents lines={numbered(roles.fallback).map(({ entry }) => ({ place: PLAN_PLACES.fallback, item: null, entry }) as const)} />,
      fields: <Fallbacks item={null} entries={roles.fallback} />,
    },
    ...more,
  ];
  const isShown = ({ part, said }: OptionalLine): boolean => said || opened === part;
  return (
    <>
      <div ref={ref} className={parts.lines} data-testid="every-item">
        <ItemLine
          icon={IconRoute}
          label={t("agents.places.coordinator")}
          {...on(EVERY_PARTS.coordinator)}
          says={
            <>
              <Agents lines={[COORDINATOR]} />
              {onlyDirects && <Beside>{t("team.directs.only")}</Beside>}
            </>
          }
        >
          <AssignmentRow line={COORDINATOR} openAsk={1} />
          <Text size="xs" c="dimmed">{coordinatorSays}</Text>
        </ItemLine>
        <ItemLine
          icon={IconUsersGroup}
          label={t("team.builders.label")}
          {...on(EVERY_PARTS.builders)}
          says={
            <>
              <Text size="sm" {...(builders === null ? { c: "dimmed" } : {})}>{buildersSay()}</Text>
              <Agents lines={numbered((builders?.seats ?? []).map(({ seat }) => seat)).map(({ entry }) => ({ place: PLAN_PLACES.anyBuilder, entry }) as const)} bare />
              {commits.value === COMMIT_POLICIES.coordinator && <Beside>{`${t("team.commits.label")}: ${t("team.commits.coordinator")}`}</Beside>}
            </>
          }
        >
          <BuildersFields />
        </ItemLine>
        {optional.filter(isShown).map(({ part, icon, label, says, fields }) => (
          <ItemLine key={part} icon={icon} label={label} {...on(part)} says={says}>
            {fields}
          </ItemLine>
        ))}
      </div>
      {!readOnly && <AddParts about={about} parts={optional.filter((line) => !isShown(line)).map(({ part, icon, label }) => ({ part, icon, label, onAdd: () => { onOpen(part); } }))} />}
    </>
  );
};
