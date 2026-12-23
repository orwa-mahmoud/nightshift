import type { CouncilCapacity, CouncilEditing, CouncilParticipant, CouncilSettings, CouncilSettingsChange, CouncilVerifying } from "@contracts/council";
import { COUNCIL_AUTONOMY, COUNCIL_CONTEXTS, COUNCIL_EDITING, COUNCIL_PACES, COUNCIL_VERIFYING } from "@contracts/council";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Button, Checkbox, Group, MultiSelect, NumberInput, Select, SimpleGrid, Stack, TagsInput, Text } from "@mantine/core";
import { useAgentTitle } from "@shared/agents/use-agents";
import { moved } from "@shared/agents/model-choices";
import { useFormat } from "@shared/format";
import { IconArrowDown, IconArrowUp } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { withSaved } from "@shared/ui/choices";
import { useClearButton } from "@shared/ui/use-clear-button";
import { inTurnOrder, isPresent, nameIn, oneOf } from "./requests";

/** The least a count can be; an empty input sets none. */
const FEWEST = 1;

/** A count from its input: a whole number, one at the least as the input itself shows it once left, or null for an empty input. Undefined while the text is no whole number. */
const wholeNumberOf = (value: string | number): number | null | undefined => {
  if (value === "") return null;
  const number = typeof value === "number" ? value : Number(value);
  return Number.isInteger(number) ? Math.max(FEWEST, number) : undefined;
};

/** A count of tokens the owner sets, sent when the input is left; empty sends none. */
const TokensField = ({ label, description, value, onChange }: Readonly<{ label: string; description: string; value: number | null | undefined; onChange: (tokens: number | null) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const [text, setText] = useState<string | number>(value ?? "");
  const commit = () => {
    const tokens = wholeNumberOf(text);
    if (tokens === undefined || tokens === (value ?? null) || (tokens === null && value === undefined)) return;
    onChange(tokens);
  };
  return (
    <NumberInput
      label={label}
      description={description}
      placeholder={t("council.settings.notSet")}
      value={text}
      onChange={setText}
      onBlur={commit}
      onKeyDown={(event) => { if (event.key === "Enter") commit(); }}
      min={FEWEST}
      allowDecimal={false}
      allowNegative={false}
      thousandSeparator
    />
  );
};

/** How many participants other than the editor read an edit back, sent when the input is left; one left empty shows the count in force again. */
const CountField = ({ label, value, onChange }: Readonly<{ label: string; value: number | null; onChange: (count: number) => void }>) => {
  const [text, setText] = useState<string | number>(value ?? "");
  const commit = () => {
    const count = wholeNumberOf(text);
    if (count === null) setText(value ?? "");
    if (count === undefined || count === null || count === value) return;
    onChange(count);
  };
  return <NumberInput label={label} value={text} onChange={setText} onBlur={commit} onKeyDown={(event) => { if (event.key === "Enter") commit(); }} min={FEWEST} allowDecimal={false} allowNegative={false} />;
};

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
  const { t: tCommon } = useTranslation();
  const title = useAgentTitle();
  const format = useFormat();
  const clearEditor = useClearButton({ label: t("council.settings.editor") });
  const present = participants.filter(isPresent);
  const people = present.map((participant) => ({ value: participant.id, label: participant.label }));
  const named = present.length > 0;
  /** Everyone to pick from, with whoever is chosen and has left since, said as such. */
  const peopleWith = (chosen: readonly string[]) => withSaved(people, chosen, (id) => t("council.settings.whoLeft", { label: nameIn(participants, id) }));
  // A mode that needs names waits for them before it is sent: the council refuses it without any.
  const [editingMode, setEditingMode] = useState<CouncilEditing | null>(null);
  const [verifyingMode, setVerifyingMode] = useState<CouncilVerifying | null>(null);
  const editing = editingMode ?? value.editing?.mode ?? null;
  const verifying = verifyingMode ?? value.verifying?.mode ?? null;
  const editors = value.editing?.mode === editing ? value.editing.editors : [];
  const verifiers = value.verifying?.mode === verifying ? value.verifying.verifiers : [];
  const turns = value.turns ?? [];
  const ordered = inTurnOrder(participants, turns);
  const options = <T extends string>(values: readonly T[], words: (value: T) => string) => values.map((option) => ({ value: option, label: words(option) }));
  const setEditing = (mode: CouncilEditing, chosen: readonly string[]) => {
    if (mode === COUNCIL_EDITING.named && chosen.length === 0) return;
    setEditingMode(null);
    onChange({ editing: { mode, editors: mode === COUNCIL_EDITING.one || mode === COUNCIL_EDITING.named ? [...chosen] : [] } });
  };
  const setVerifying = (mode: CouncilVerifying, count: number | null, chosen: readonly string[]) => {
    if (mode === COUNCIL_VERIFYING.others && count === null) return;
    if (mode === COUNCIL_VERIFYING.named && chosen.length === 0) return;
    setVerifyingMode(null);
    onChange({ verifying: { mode, count: mode === COUNCIL_VERIFYING.others ? (count ?? 0) : 0, verifiers: mode === COUNCIL_VERIFYING.named ? [...chosen] : [] } });
  };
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
                : t("council.settings.running", { running: running.map(([host, count]) => `${title(host)} ${format.number(count)}`).join(", ") })}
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
        <Stack gap={4}>
          <Select
            label={t("council.settings.editing")}
            {...(named ? {} : { description: t("council.settings.namedLater") })}
            placeholder={t("council.settings.councilDefault")}
            data={Object.values(COUNCIL_EDITING).map((option) => ({ value: option, label: t(`council.settings.editings.${option}`), disabled: option === COUNCIL_EDITING.named && !named }))}
            value={editing}
            onChange={(next) => {
              const mode = oneOf(Object.values(COUNCIL_EDITING), next);
              if (mode === null) return;
              setEditingMode(mode);
              setEditing(mode, []);
            }}
            allowDeselect={false}
          />
          {editing === COUNCIL_EDITING.one && named && (
            <Select
              label={t("council.settings.editor")}
              placeholder={t("council.settings.firstParticipant")}
              data={peopleWith(editors)}
              value={editors[0] ?? null}
              onChange={(next) => { setEditing(COUNCIL_EDITING.one, next === null ? [] : [next]); }}
              clearable
              clearButtonProps={clearEditor}
            />
          )}
          {editing === COUNCIL_EDITING.named && (
            <MultiSelect
              label={t("council.settings.editors")}
              description={t("council.settings.atLeastOne")}
              data={peopleWith(editors)}
              searchable
              nothingFoundMessage={tCommon("states.noMatch")}
              value={[...editors]}
              onChange={(next) => { setEditing(COUNCIL_EDITING.named, next); }}
            />
          )}
        </Stack>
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
              key={String(value.verifying?.count)}
              label={t("council.settings.verifierCount")}
              value={value.verifying?.mode === COUNCIL_VERIFYING.others ? value.verifying.count : null}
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
      {named && (
        <Stack gap={4} data-testid="council-turns">
          <Group justify="space-between">
            <Text size="sm" fw={500}>
              {t("council.settings.turns")}
            </Text>
            <Button size="compact-xs" variant="subtle" disabled={turns.length === 0} onClick={() => { onChange({ turns: [] }); }}>
              {t("council.settings.ownOrder")}
            </Button>
          </Group>
          {ordered.map((participant, index) => (
            <Group key={participant.id} gap="xs" wrap="nowrap" data-testid="council-turn">
              <Text size="sm" style={{ flex: 1 }}>
                {format.number(index + 1)}. <bdi>{participant.label}</bdi>
              </Text>
              <ActionIcon
                size="sm"
                variant="subtle"
                aria-label={t("council.settings.earlier", { label: participant.label })}
                disabled={index === 0}
                onClick={() => { onChange({ turns: moved(ordered.map((entry) => entry.id), participant.id, index - 1) }); }}
              >
                <IconArrowUp size={14} />
              </ActionIcon>
              <ActionIcon
                size="sm"
                variant="subtle"
                aria-label={t("council.settings.later", { label: participant.label })}
                disabled={index === ordered.length - 1}
                onClick={() => { onChange({ turns: moved(ordered.map((entry) => entry.id), participant.id, index + 1) }); }}
              >
                <IconArrowDown size={14} />
              </ActionIcon>
            </Group>
          ))}
        </Stack>
      )}
    </Stack>
  );
};
