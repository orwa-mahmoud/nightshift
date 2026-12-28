import type { CouncilCapacity, CouncilParticipant, CouncilSettings, CouncilSettingsChange } from "@contracts/council";
import { COUNCIL_AUTONOMY, COUNCIL_CONTEXTS, COUNCIL_PACES } from "@contracts/council";
import { NAMESPACES } from "@core/constants";
import { Checkbox, Select, SimpleGrid, Stack, TagsInput, Text } from "@mantine/core";
import { useAgentTitle } from "@shared/agents/use-agents";
import { useFormat } from "@shared/format";
import { type ReactNode, useId } from "react";
import { useTranslation } from "react-i18next";
import { TokensField } from "./CountFields";
import { EditingField } from "./EditingField";
import { isPresent, oneOf } from "./requests";
import { TurnsField } from "./TurnsField";
import { VerifyingField } from "./VerifyingField";

interface Props {
  /** The settings in force. */
  readonly value: CouncilSettings;
  /** The council's participants, which the settings that name participants pick from; none before it starts. */
  readonly participants: readonly CouncilParticipant[];
  readonly capacity?: CouncilCapacity;
  /** Exactly the change the owner made, one setting at a time. */
  readonly onChange: (change: CouncilSettingsChange) => void;
}

/** The form's own width at which two fields stand beside each other. */
const BESIDE = { base: 1, "32rem": 2 } as const;

/** Fields that belong together, under what they are about. */
const Part = ({ title, children }: Readonly<{ title: string; children: ReactNode }>) => {
  const id = useId();
  return (
    <Stack gap="sm" role="group" aria-labelledby={id}>
      <Text id={id} size="sm" fw={600}>
        {title}
      </Text>
      {children}
    </Stack>
  );
};

/** Every default of a council the owner can change, each sent on its own as it changes. */
export const CouncilSettingsForm = ({ value, participants, capacity, onChange }: Props) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const title = useAgentTitle();
  const format = useFormat();
  const present = participants.some(isPresent);
  const options = <T extends string>(values: readonly T[], words: (value: T) => string) => values.map((option) => ({ value: option, label: words(option) }));
  const running = Object.entries(capacity?.running ?? {});
  return (
    <Stack gap="lg" data-testid="council-settings">
      <Part title={t("council.settings.parts.talk")}>
        <SimpleGrid type="container" cols={BESIDE} spacing="md">
          <Select
            label={t("council.settings.autonomy")}
            description={t("council.settings.autonomyHint")}
            data={options(Object.values(COUNCIL_AUTONOMY), (option) => t(`council.settings.autonomies.${option}`))}
            value={value.autonomy}
            onChange={(next) => { const autonomy = oneOf(Object.values(COUNCIL_AUTONOMY), next); if (autonomy !== null) onChange({ autonomy }); }}
            allowDeselect={false}
          />
          <Stack gap={4}>
            <Select
              label={t("council.settings.pace")}
              description={t("council.settings.paceHint")}
              data={options(Object.values(COUNCIL_PACES), (option) => t(`council.settings.paces.${option}`))}
              value={value.pace}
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
          <Select
            label={t("council.settings.context")}
            description={t("council.settings.contextHint")}
            data={options(Object.values(COUNCIL_CONTEXTS), (option) => t(`council.settings.contexts.${option}`))}
            value={value.context}
            onChange={(next) => { const context = oneOf(Object.values(COUNCIL_CONTEXTS), next); if (context !== null) onChange({ context }); }}
            allowDeselect={false}
          />
          <Checkbox
            label={t("council.settings.independentFirst")}
            description={t("council.settings.independentFirstHint")}
            checked={value.independentFirst}
            onChange={(event) => { onChange({ independentFirst: event.currentTarget.checked }); }}
          />
        </SimpleGrid>
        {present && <TurnsField participants={participants} turns={value.turns} onChange={onChange} />}
      </Part>
      <Part title={t("council.settings.parts.plan")}>
        <TagsInput
          label={t("council.settings.ownerDecides")}
          description={t("council.settings.ownerDecidesHint")}
          placeholder={t("council.settings.ownerDecidesPlaceholder")}
          value={[...value.ownerDecides]}
          onChange={(next) => { onChange({ ownerDecides: next }); }}
        />
        <SimpleGrid type="container" cols={BESIDE} spacing="md">
          <EditingField value={value.editing} participants={participants} onChange={onChange} />
          <VerifyingField value={value.verifying} participants={participants} onChange={onChange} />
        </SimpleGrid>
      </Part>
      <Part title={t("council.settings.parts.limits")}>
        <SimpleGrid type="container" cols={BESIDE} spacing="md">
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
      </Part>
    </Stack>
  );
};
