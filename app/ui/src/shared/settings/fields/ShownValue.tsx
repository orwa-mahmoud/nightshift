import type { RuleSetting } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { type SeatParts, seatOfParts } from "@shared/agents/use-seat-offer";
import { useSeatName } from "@shared/agents/use-seat-name";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { useRuleWords } from "../rule-words";
import { CADENCE_SETTING, cadenceOf } from "./CadenceField";
import { PROFILE_SETTING, useProfileName } from "./ChoiceField";
import { entriesIn } from "./entries";
import { useEntryLine } from "./EntryList";
import { textIn, wordsIn } from "./field";
import { partsIn, seatsIn } from "./seat-parts";

/** The items of a list in one line, or what a list without any means. */
const useListed = (setting: RuleSetting) => {
  const { i18n } = useTranslation();
  const { emptyOf } = useRuleWords();
  return (items: readonly string[]): string => (items.length === 0 ? emptyOf(setting) : new Intl.ListFormat(i18n.resolvedLanguage ?? i18n.language, { type: "unit" }).format(items));
};

/** The seats a value names, one for a setting that holds one. */
const seatsOf = ({ kind }: RuleSetting, value: unknown): readonly SeatParts[] => (kind === "seat" ? [partsIn(value)] : seatsIn(value)).filter((seat) => seat.host !== "");

/** Any value a setting can have, in the person's words. An agent goes by the word it is saved under. */
export const useSettingValue = (setting: RuleSetting): ((value: unknown) => string) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { choice } = useRuleWords();
  const listed = useListed(setting);
  const lineOf = useEntryLine(setting);
  const cadence = (value: string): string => {
    const { count, unit } = cadenceOf(value);
    return count === "" ? value : [count, t(`rules.cadence.${unit}`)].join(" ");
  };
  return (value) => {
    switch (setting.kind) {
      case "switch":
        return t(value === true ? "rules.on" : "rules.off");
      case "words":
      case "paths":
        return listed(wordsIn(value));
      case "picks":
        return listed(wordsIn(value).map((word) => choice(word, setting.name)));
      case "seat":
      case "seats":
        return listed(seatsOf(setting, value).map(({ host, model, effort }) => [host, model, effort].filter((part) => part !== "").join(" · ")));
      case "rows":
      case "entries":
        return listed(entriesIn({ kind: setting.kind, value }).map(lineOf));
      default:
        if (typeof value === "number") return String(value);
        if (typeof value !== "string") return t("rules.none");
        if (value === "") return t("rules.empty");
        if (setting.name === CADENCE_SETTING) return cadence(value);
        return setting.choices.includes(value) ? choice(value, setting.name) : value;
    }
  };
};

interface Props {
  readonly projectId: string;
  readonly setting: RuleSetting;
  /** A value the setting has, or would have. */
  readonly value: unknown;
  readonly children: (said: string) => ReactNode;
}

const SeatValue = ({ projectId, setting, value, children }: Props) => {
  const nameOf = useSeatName(projectId);
  const listed = useListed(setting);
  return children(listed(seatsOf(setting, value).flatMap((parts) => {
    const seat = seatOfParts(parts);
    return seat === null ? [] : [nameOf(seat)];
  })));
};

const ProfileValue = ({ projectId, setting, value, children }: Props) => {
  const nameOf = useProfileName(projectId);
  const { emptyOf } = useRuleWords();
  return children(textIn(value) === "" ? emptyOf(setting) : nameOf(textIn(value)));
};

const PlainValue = ({ setting, value, children }: Props) => children(useSettingValue(setting)(value));

/** Gives a value of a setting to `children` in the person's words. The agents and the profiles are asked for their names only where one is shown. */
export const ShownValue = (props: Props) => {
  const { kind, name } = props.setting;
  if (kind === "seat" || kind === "seats") return <SeatValue {...props} />;
  return name === PROFILE_SETTING ? <ProfileValue {...props} /> : <PlainValue {...props} />;
};
