import type { CouncilCapacity, CouncilParticipant, CouncilSettings, CouncilSettingsChange } from "@contracts/council";
import { COUNCIL_AUTONOMY, COUNCIL_CONTEXTS, COUNCIL_PACES } from "@contracts/council";
import { NAMESPACES } from "@core/constants";
import { Checkbox, Select, SimpleGrid, Stack, TagsInput, Text } from "@mantine/core";
import { useAgentTitle } from "@shared/agents/use-agents";
import { useFormat } from "@shared/format";
import { useTranslation } from "react-i18next";
import { TokensField } from "./CountFields";
import { EditingField } from "./EditingField";
import { isPresent, oneOf } from "./requests";
import { TurnsField } from "./TurnsField";
import { VerifyingField } from "./VerifyingField";

interface Props {
  /** The settings in force; a field left out is the council's own default, not known before the council exists. */
  readonly value: Partial<CouncilSettings>;
  /** The council's participants, which the settings that name participants pick from; none before it starts. */
  readonly participants: readonly CouncilParticipant[];
  readonly capacity?: CouncilCapacity;
  /** Exactly the change the owner made, one setting at a time. */
  readonly onChange: (change: CouncilSettingsChange) => void;
}

/** Every default of a council the owner can change, each sent on its own as it changes. */
export const CouncilSettingsForm = ({ value, participants, capacity, onChange }: Props) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const title = useAgentTitle();
  const format = useFormat();
  const present = participants.some(isPresent);
  const options = <T extends string>(values: readonly T[], words: (value: T) => string) => values.map((option) => ({ value: option, label: words(option) }));
  const running = Object.entries(capacity?.running ?? {});
  return (
    <Stack gap="md" data-testid="council-settings">
      <SimpleGrid cols={{ base: 1, sm: 2 }} spacing="md">
        <Select
          label={t("council.settings.context")}
          description={t("council.settings.contextHint")}
          placeholder={t("council.settings.councilDefault")}
          data={options(Object.values(COUNCIL_CONTEXTS), (option) => t(`council.settings.contexts.${option}`))}
          value={value.context ?? null}
          onChange={(next) => { const context = oneOf(Object.values(COUNCIL_CONTEXTS), next); if (context !== null) onChange({ context }); }}
          allowDeselect={false}
        />
        <Select
          label={t("council.settings.autonomy")}
          description={t("council.settings.autonomyHint")}
          placeholder={t("council.settings.councilDefault")}
          data={options(Object.values(COUNCIL_AUTONOMY), (option) => t(`council.settings.autonomies.${option}`))}
          value={value.autonomy ?? null}
          onChange={(next) => { const autonomy = oneOf(Object.values(COUNCIL_AUTONOMY), next); if (autonomy !== null) onChange({ autonomy }); }}
          allowDeselect={false}
        />
        <Checkbox
          label={t("council.settings.independentFirst")}
          description={t("council.settings.independentFirstHint")}
          checked={value.independentFirst ?? false}
          indeterminate={value.independentFirst === undefined}
          onChange={(event) => { onChange({ independentFirst: event.currentTarget.checked }); }}
        />
        <Stack gap={4}>
          <Select
            label={t("council.settings.pace")}
            description={t("council.settings.paceHint")}
            placeholder={t("council.settings.councilDefault")}
            data={options(Object.values(COUNCIL_PACES), (option) => t(`council.settings.paces.${option}`))}
            value={value.pace ?? null}
            onChange={(next) => { const pace = oneOf(Object.values(COUNCIL_PACES), next); if (pace !== null) onChange({ pace }); }}
            allowDeselect={false}
          />
          {capacity !== undefined && (
            <Text size="xs" c="dimmed" data-testid="council-capacity">
              {t("council.settings.capacity", { cpus: format.number(capacity.cpus) })}{" "}
              {running.length === 0
                ? t("council.settings.nothingRunning")
                : t("council.settings.running", { running: format.names(running.map(([host, count]) => `${title(host)} ${format.number(count)}`)) })}
            </Text>
          )}
        </Stack>
      </SimpleGrid>
      <TagsInput
        label={t("council.settings.ownerDecides")}
        description={t("council.settings.ownerDecidesHint")}
        placeholder={value.ownerDecides === undefined ? t("council.settings.councilDefault") : t("council.settings.ownerDecidesPlaceholder")}
        value={[...(value.ownerDecides ?? [])]}
        onChange={(next) => { onChange({ ownerDecides: next }); }}
      />
      <SimpleGrid cols={{ base: 1, sm: 2 }} spacing="md">
        <EditingField value={value.editing} participants={participants} onChange={onChange} />
        <VerifyingField value={value.verifying} participants={participants} onChange={onChange} />
      </SimpleGrid>
      <SimpleGrid cols={{ base: 1, sm: 2 }} spacing="md">
        <TokensField
          key={`warn-${String(value.warnAtTokens)}`}
          label={t("council.settings.warnAtTokens")}
          description={t("council.settings.warnAtTokensHint")}
          value={value.warnAtTokens}
          onChange={(warnAtTokens) => { onChange({ warnAtTokens }); }}
        />
        <TokensField
          key={`budget-${String(value.budgetTokens)}`}
          label={t("council.settings.budgetTokens")}
          description={t("council.settings.budgetTokensHint")}
          value={value.budgetTokens}
          onChange={(budgetTokens) => { onChange({ budgetTokens }); }}
        />
      </SimpleGrid>
      {present && <TurnsField participants={participants} turns={value.turns ?? []} onChange={onChange} />}
    </Stack>
  );
};
