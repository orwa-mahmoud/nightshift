import type { ItemCompetition } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { seatOf } from "@contracts/agents";
import { useFormat } from "@shared/format";
import { useSeatName } from "@shared/agents/use-seat-name";
import { useTranslation } from "react-i18next";

/** An agent and its model by the names the pickers give them; words that name no agent stay as written. */
export const useSeatWords = (projectId: string): ((seat: string) => string) => {
  const nameOf = useSeatName(projectId);
  return (text) => {
    const seat = seatOf(text);
    return seat === null ? text : nameOf(seat);
  };
};

/** The number of the Judge a verdict's record names. */
const JUDGE_NAMED = /^judge (\d+)/u;
/** Who else a verdict's record names, in the words it keeps them in. */
const DECIDERS_NAMED: Readonly<Record<string, "competition.judge.person" | "competition.judge.coordinator" | "competition.judge.vote">> = {
  "the person": "competition.judge.person",
  "the coordinator": "competition.judge.coordinator",
  "the vote": "competition.judge.vote",
};

/** Who gave a verdict, from the words its record keeps; a name stays as written. */
export const useDecider = () => {
  const { t } = useTranslation(NAMESPACES.shifts);
  return (by: string): string => {
    const judge = JUDGE_NAMED.exec(by)?.[1];
    if (judge !== undefined) return t("competition.judgeNumber", { number: judge });
    const known = DECIDERS_NAMED[by];
    return known === undefined ? by : t(known);
  };
};

/** Who judges, in the person's words. */
export const useJudgeWords = (projectId: string) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const seatWords = useSeatWords(projectId);
  return (judge: ItemCompetition["judge"]): string => {
    const others = [...(judge.coordinator ? [t("competition.judge.coordinator")] : []), ...judge.models.map(seatWords)];
    if (!judge.person) return format.names(others);
    return others.length === 0 ? t("competition.judge.person") : t("competition.judge.personAfter", { others: format.names(others) });
  };
};
