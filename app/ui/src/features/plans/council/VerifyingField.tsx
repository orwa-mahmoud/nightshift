import type { CouncilVerifying, CouncilParticipant, CouncilSettings, CouncilSettingsChange } from "@contracts/council";
import { COUNCIL_VERIFYING } from "@contracts/council";
import { NAMESPACES } from "@core/constants";
import { MultiSelect, Select, Stack } from "@mantine/core";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { CountField, FEWEST } from "./CountFields";
import { oneOf } from "./requests";
import { usePeople } from "./use-people";

/** Who reads an edit back before it stands: nobody, a number of the others, or the ones named. */
export const VerifyingField = ({ value, participants, onChange }: Readonly<{ value: CouncilSettings["verifying"] | undefined; participants: readonly CouncilParticipant[]; onChange: (change: CouncilSettingsChange) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const { named, peopleWith } = usePeople(participants);
  // A mode that needs names waits for them before it is sent: the council refuses it without any.
  const [verifyingMode, setVerifyingMode] = useState<CouncilVerifying | null>(null);
  const verifying = verifyingMode ?? value?.mode ?? null;
  const verifiers = value?.mode === verifying ? value.verifiers : [];
  const setVerifying = (mode: CouncilVerifying, count: number | null, chosen: readonly string[]) => {
    if (mode === COUNCIL_VERIFYING.others && count === null) return;
    if (mode === COUNCIL_VERIFYING.named && chosen.length === 0) return;
    setVerifyingMode(null);
    onChange({ verifying: { mode, count: mode === COUNCIL_VERIFYING.others ? (count ?? 0) : 0, verifiers: mode === COUNCIL_VERIFYING.named ? [...chosen] : [] } });
  };
  return (
    <Stack gap={4}>
      <Select
        label={t("council.settings.verifying")}
        {...(named ? {} : { description: t("council.settings.namedLater") })}
        placeholder={t("council.settings.councilDefault")}
        data={Object.values(COUNCIL_VERIFYING).map((option) => ({ value: option, label: t(`council.settings.verifyings.${option}`), disabled: option === COUNCIL_VERIFYING.named && !named }))}
        value={verifying}
        onChange={(next) => {
          const mode = oneOf(Object.values(COUNCIL_VERIFYING), next);
          if (mode === null) return;
          setVerifyingMode(mode);
          setVerifying(mode, FEWEST, []);
        }}
        allowDeselect={false}
      />
      {verifying === COUNCIL_VERIFYING.others && (
        <CountField
          key={String(value?.count)}
          label={t("council.settings.verifierCount")}
          value={value?.mode === COUNCIL_VERIFYING.others ? value.count : null}
          onChange={(count) => { setVerifying(COUNCIL_VERIFYING.others, count, []); }}
        />
      )}
      {verifying === COUNCIL_VERIFYING.named && (
        <MultiSelect
          label={t("council.settings.verifiers")}
          description={t("council.settings.atLeastOne")}
          data={peopleWith(verifiers)}
          searchable
          nothingFoundMessage={tCommon("states.noMatch")}
          value={[...verifiers]}
          onChange={(next) => { setVerifying(COUNCIL_VERIFYING.named, null, next); }}
        />
      )}
    </Stack>
  );
};
