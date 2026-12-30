import { ERROR_CODES } from "@contracts/api";
import type { PersonSetting } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { errorCodeOf } from "@shared/api/client";
import { SigningChoices, SigningProblem } from "@shared/attestation/SigningChoices";
import { usePerson, useUpdatePerson } from "@shared/settings/use-settings";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Switch } from "@mantine/core";
import { SavingTextInput } from "./SettingInputs";
import { useFound } from "./search";
import { SettingRow } from "./SettingRow";

/** What stands for a name while it is empty: an example of it, and a line about it. */
interface Unset {
  readonly placeholder: string;
  readonly description: string;
}

/** One of the person's names. An empty one is taken off; one the records cannot hold stays in the box with the reason. */
const NameRow = ({ field, person, unset }: Readonly<{ field: "name" | "computer"; person: PersonSetting; unset?: Unset }>) => {
  const { t } = useTranslation(NAMESPACES.settings);
  const { t: tCommon } = useTranslation();
  const update = useUpdatePerson();
  const current = person[field];
  const [value, setValue] = useState(current);
  useEffect(() => { setValue(current); }, [current]);
  const save = () => {
    const next = value.trim().replaceAll(/\s+/g, " ");
    setValue(next);
    if (next === current) update.reset();
    else update.mutate({ [field]: next });
  };
  const problem = (error: Error): string => {
    const code = errorCodeOf(error);
    return code === ERROR_CODES.invalidSettings ? t("person.refused") : tCommon(`errors.${code}`);
  };
  return (
    <SettingRow label={t(`person.${field}.label`)} hint={t(`person.${field}.hint`)} alignTop>
      {(labelId) => (
        <SavingTextInput
          aria-labelledby={labelId}
          value={value}
          onChange={(event) => { setValue(event.currentTarget.value); }}
          onSave={save}
          {...(value === "" ? unset : undefined)}
          inputWrapperOrder={["input", "description", "error"]}
          error={update.error === null ? null : problem(update.error)}
          autoComplete="off"
        />
      )}
    </SettingRow>
  );
};

/** Whether what the person does is signed, and once it is, which of it. Turning it on makes their key when they have none. */
const SigningRows = ({ signing }: Readonly<{ signing: PersonSetting["signing"] }>) => {
  const { t } = useTranslation(NAMESPACES.settings);
  const update = useUpdatePerson();
  const isFound = useFound(t("signing.label"), t("signing.hint"));
  if (!isFound) return null;
  return (
    <>
      <SettingRow label={t("signing.label")} hint={t("signing.hint")}>
        {(labelId) => <Switch aria-labelledby={labelId} checked={signing.on} disabled={update.isPending} onChange={(event) => { update.mutate({ signing: { on: event.currentTarget.checked } }); }} />}
      </SettingRow>
      {signing.on && <SigningChoices signing={signing} busy={update.isPending} onChange={(change) => { update.mutate({ signing: change }); }} />}
      <SigningProblem error={update.error} />
    </>
  );
};

/** Who the person is on their records, whether they sign them, and which computer they work on: for every project, and never kept in one. */
export const PersonSection = () => {
  const { t } = useTranslation(NAMESPACES.settings);
  const { data: person, isPending, error, refetch } = usePerson();
  return (
    <Section title={t("person.title")}>
      <QueryState isPending={isPending} error={error} hasData={person !== undefined} onRetry={() => void refetch()}>
        {person !== undefined && (
          <>
            <NameRow field="name" person={person} unset={{ placeholder: person.gitName, description: person.gitName === "" ? t("person.name.missing") : t("person.name.fromGit") }} />
            <NameRow field="computer" person={person} />
            <SigningRows signing={person.signing} />
          </>
        )}
      </QueryState>
    </Section>
  );
};
