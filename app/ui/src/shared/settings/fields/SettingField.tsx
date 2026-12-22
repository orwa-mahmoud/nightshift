import type { RuleSetting } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Switch } from "@mantine/core";
import { useTranslation } from "react-i18next";
import { useRuleWords } from "../rule-words";
import { CADENCE_SETTING, CadenceField } from "./CadenceField";
import { ChoiceField, PROFILE_SETTING, ProfileField } from "./ChoiceField";
import { EntryList } from "./EntryList";
import { type FieldProps, textIn, wordsIn } from "./field";
import { PathField } from "./PathField";
import { PathList } from "./PathList";
import { PickList } from "./PickList";
import { SeatField, SeatList } from "./SeatField";
import { TypedField } from "./TypedField";
import { WordList } from "./WordList";

const FIELD_WIDTH = 260;
const NUMBER_WIDTH = 140;

/** The kinds whose field has lines or several parts, and stands under the setting's words instead of beside them. */
const WIDE_KINDS: ReadonlySet<RuleSetting["kind"]> = new Set(["words", "picks", "paths", "seat", "seats", "rows", "entries"]);
export const isWide = (setting: RuleSetting): boolean => WIDE_KINDS.has(setting.kind);

/** A whole number, or none where the setting takes none. */
const NumberField = ({ setting, label, disabled, onSave }: FieldProps) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const least = setting.minimum ?? 0;
  const check = (typed: string): string | null => {
    if (typed.trim() === "") return setting.nullable ? null : t("rules.needsNumber", { min: least });
    const said = Number(typed);
    return Number.isInteger(said) && said >= least ? null : t("rules.needsNumber", { min: least });
  };
  return <TypedField label={label} start={textIn(setting.value)} number width={NUMBER_WIDTH} disabled={disabled} check={check} onSave={(typed) => { onSave(typed.trim() === "" ? null : Number(typed)); }} />;
};

const anyWords = (): null => null;

/** The field a setting's kind takes. */
export const SettingField = (props: FieldProps) => {
  const { projectId, setting, label, disabled, refusal, onSave } = props;
  const { emptyOf } = useRuleWords();
  switch (setting.kind) {
    case "switch":
      return <Switch aria-label={label} checked={setting.value === true} disabled={disabled} onChange={(event) => { onSave(event.currentTarget.checked); }} />;
    case "choice":
      return setting.name === PROFILE_SETTING ? <ProfileField {...props} /> : <ChoiceField {...props} />;
    case "number":
      return <NumberField {...props} />;
    case "text":
      if (setting.name === CADENCE_SETTING) return <CadenceField {...props} />;
      return setting.path === null ? (
        <TypedField label={label} start={textIn(setting.value)} width={FIELD_WIDTH} disabled={disabled} check={anyWords} onSave={onSave} />
      ) : (
        <PathField projectId={projectId} setting={setting.name} label={label} value={textIn(setting.value)} path={setting.path} disabled={disabled} refusal={refusal} onSave={onSave} />
      );
    case "words":
      return <WordList {...props} />;
    case "picks":
      return <PickList {...props} />;
    case "paths":
      return <PathList projectId={projectId} setting={setting.name} label={label} paths={wordsIn(setting.value)} path={setting.path ?? "folder"} ordered={setting.ordered} empty={emptyOf(setting)} disabled={disabled} refusal={refusal} onSave={onSave} />;
    case "seat":
      return <SeatField {...props} />;
    case "seats":
      return <SeatList {...props} />;
    case "rows":
    case "entries":
      return <EntryList {...props} />;
  }
};
