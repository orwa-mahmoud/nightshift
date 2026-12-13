import type { CouncilAction, CouncilDetail, CouncilParticipant, CouncilSettingsChange, ParticipantChange, ParticipantRequest } from "@contracts/council";
import { COUNCIL_ACTIONS, COUNCIL_CONTEXTS, COUNCIL_ENTRY_KINDS } from "@contracts/council";
import { CHARACTER_SCOPES } from "@contracts/characters";
import { SESSION_PURPOSES } from "@contracts/chat";
import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { Badge, Button, Group, MultiSelect, Paper, Select, Stack, TagsInput, Text, Textarea, TextInput } from "@mantine/core";
import { useAgentTitle } from "@shared/agents/use-agents";
import { useAction } from "@shared/catalog/context";
import { chooseCharacter, refreshCharacters } from "@shared/characters/api";
import { CharacterPicker, EffectiveCharacterTag, usePlainView } from "@shared/characters/characters";
import { useChatPanel } from "@shared/chat/panel";
import { useFormat } from "@shared/format";
import { useProjectTrail } from "@shared/projects/project-trail";
import { PageHeading } from "@shared/ui/PageActions";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import surfaces from "@shared/ui/surfaces.module.css";
import { IconMessages, IconPlayerStop, IconUserMinus } from "@tabler/icons-react";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useParams } from "react-router";
import { usePlan } from "../api";
import { planPagePath } from "../paths";
import { addParticipant, changeParticipant, changeSettings, decide, refreshCouncil, removeParticipant, sendMessage, stopCouncil, useCouncil } from "./api";
import { CouncilEntries } from "./CouncilEntries";
import { CouncilSettingsForm } from "./CouncilSettingsForm";
import {
  actionOf,
  EMPTY_SEAT,
  groupRecipient,
  groupsOf,
  isPresent,
  messageRequestOf,
  numberOf,
  oneOf,
  optionalTexts,
  participantArgument,
  participantChangeArgument,
  participantRecipient,
  participantRequestOf,
  requiredText,
  type SeatDraft,
  settingsArgument,
} from "./requests";
import { PARTICIPANT_SCHEMA, SETTINGS_SCHEMA } from "./schemas";
import { SeatFields } from "./SeatFields";
import { CouncilProblem, useCouncilCall } from "./use-council-call";

const STATE_COLOURS = { idle: "gray", answering: "blue", stopped: "red", left: "gray" } as const;

/** The owner's buttons, in the order they are offered; each sends the message with its action. */
const ACTION_ORDER: readonly CouncilAction[] = [COUNCIL_ACTIONS.ask, COUNCIL_ACTIONS.challenge, COUNCIL_ACTIONS.verify, COUNCIL_ACTIONS.compare, COUNCIL_ACTIONS.apply];

/** Every change the council takes, each the same for a click and for the assistant, followed by reading the council again. */
const useCouncilChanges = (projectId: string, councilId: string) => {
  const queryClient = useQueryClient();
  const after = async <T,>(change: Promise<T>): Promise<T> => {
    const result = await change;
    refreshCouncil(queryClient, projectId, councilId);
    return result;
  };
  return {
    message: (text: string, action: CouncilAction, picked: readonly string[]) => after(sendMessage(councilId, messageRequestOf(text, action, picked))),
    /** A message whose recipients are named as the council takes them, by participant id, label or group. */
    messageTo: (text: string, action: CouncilAction, to: readonly string[] | undefined) => after(sendMessage(councilId, { text, action, ...(to === undefined ? {} : { to }) })),
    join: (request: ParticipantRequest) => after(addParticipant(councilId, request)),
    leave: (participantId: string) => after(removeParticipant(councilId, participantId)),
    participant: (participantId: string, change: ParticipantChange) => after(changeParticipant(councilId, participantId, change)),
    /** A character for one participant alone; null follows the project's or the person's choice again. */
    character: async (participantId: string, character: string | null) => {
      refreshCharacters(queryClient, await after(chooseCharacter({ scope: CHARACTER_SCOPES.participant, target: participantId, council: councilId, character })));
    },
    settings: (change: CouncilSettingsChange) => after(changeSettings(councilId, change)),
    decide: (question: number, text: string) => after(decide(councilId, { question, text })),
    stop: () => after(stopCouncil(councilId)),
  };
};

type Changes = ReturnType<typeof useCouncilChanges>;

/** One participant: its seat, where it stands, its usage, its conversation, and what the owner can change about it. */
const ParticipantRow = ({ projectId, participant, groups, changes }: Readonly<{ projectId: string; participant: CouncilParticipant; groups: readonly string[]; changes: Changes }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const title = useAgentTitle();
  const format = useFormat();
  const panel = useChatPanel();
  const call = useCouncilCall("council.participant");
  const characterCall = useCouncilCall("council.character");
  const plain = usePlainView();
  const [label, setLabel] = useState(participant.label);
  const present = isPresent(participant);
  const seat = [title(participant.seat.host), participant.seat.connection, participant.seat.model, participant.seat.effort].filter((part): part is string => part !== null && part !== "").join(" · ");
  const commitLabel = () => {
    const next = label.trim();
    if (next === "" || next === participant.label) return;
    void call.run(() => changes.participant(participant.id, { label: next }));
  };
  return (
    <Paper p="sm" radius="md" className={surfaces.solid} data-testid="council-participant" data-participant={participant.id} style={{ opacity: present ? 1 : 0.6 }}>
      <Stack gap="xs">
        <Group justify="space-between" wrap="nowrap" align="flex-start">
          <Stack gap={2} style={{ minInlineSize: 0 }}>
            <Text fw={600} size="sm">
              {participant.label}
            </Text>
            <Text size="xs" c="dimmed" style={{ overflowWrap: "anywhere" }}>
              {seat}
            </Text>
          </Stack>
          <Group gap={6} wrap="nowrap" style={{ flex: "none" }}>
            {participant.edits && <Badge variant="light" color="violet">{t("council.participants.edits")}</Badge>}
            <Badge variant="light" color={STATE_COLOURS[participant.state]}>
              {t(`council.participants.states.${participant.state}`)}
            </Badge>
          </Group>
        </Group>
        {!plain && (
          <Group gap="xs" wrap="wrap" data-testid="council-character">
            <EffectiveCharacterTag effective={participant.character} />
            {present && (
              <CharacterPicker
                effective={participant.character}
                scope={CHARACTER_SCOPES.participant}
                label={t("council.participants.characterOf", { label: participant.label })}
                place={participant.label}
                busy={characterCall.pending}
                onChoose={(character) => { void characterCall.run(() => changes.character(participant.id, character)); }}
              />
            )}
          </Group>
        )}
        <CouncilProblem error={characterCall.error} />
        <Text size="xs" data-testid="council-usage">
          {participant.usedTokens === null ? t("council.participants.noUsage") : t("council.participants.usage", { tokens: format.number(participant.usedTokens) })}
        </Text>
        {present && (
          <Group align="flex-end" gap="xs">
            <TextInput
              label={t("council.seat.label")}
              aria-label={t("council.participants.labelOf", { label: participant.label })}
              value={label}
              onChange={(event) => { setLabel(event.currentTarget.value); }}
              onBlur={commitLabel}
              onKeyDown={(event) => { if (event.key === "Enter") commitLabel(); }}
              style={{ flex: 1, minInlineSize: 120 }}
            />
            <TagsInput
              label={t("council.seat.groups")}
              aria-label={t("council.participants.groupsOf", { label: participant.label })}
              data={[...groups]}
              value={[...participant.groups]}
              onChange={(next) => { void call.run(() => changes.participant(participant.id, { groups: next })); }}
              style={{ flex: 1, minInlineSize: 140 }}
            />
            <Select
              label={t("council.seat.context")}
              aria-label={t("council.participants.contextOf", { label: participant.label })}
              placeholder={t("council.followsCouncil")}
              data={Object.values(COUNCIL_CONTEXTS).map((value) => ({ value, label: t(`council.settings.contexts.${value}`) }))}
              value={participant.context}
              onChange={(next) => { void call.run(() => changes.participant(participant.id, { context: oneOf(Object.values(COUNCIL_CONTEXTS), next) })); }}
              clearable
              style={{ flex: 1, minInlineSize: 140 }}
            />
          </Group>
        )}
        <Group gap="xs">
          <Button size="compact-xs" variant="light" leftSection={<IconMessages size={14} />} onClick={() => { panel.open({ sessionId: participant.sessionId, purpose: SESSION_PURPOSES.plan, projectId }); }}>
            {t("council.participants.open")}
          </Button>
          {present && (
            <Button
              size="compact-xs"
              variant="subtle"
              color="red"
              leftSection={<IconUserMinus size={14} />}
              aria-label={t("council.participants.leaveOf", { label: participant.label })}
              onClick={() => { void call.run(() => changes.leave(participant.id)); }}
            >
              {t("council.participants.leave")}
            </Button>
          )}
        </Group>
        <CouncilProblem error={call.error} />
      </Stack>
    </Paper>
  );
};

/** A new participant, seated while the discussion goes on. */
const JoinForm = ({ projectId, groups, changes }: Readonly<{ projectId: string; groups: readonly string[]; changes: Changes }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const [seat, setSeat] = useState<SeatDraft>(EMPTY_SEAT);
  const call = useCouncilCall("council.join");
  const request = participantRequestOf(seat);
  return (
    <Stack gap="xs" data-testid="council-join">
      <SeatFields projectId={projectId} seat={seat} groups={groups} name={t("council.participants.newSeat")} onChange={setSeat} />
      <Button
        size="xs"
        variant="light"
        disabled={request === null}
        loading={call.pending}
        style={{ alignSelf: "flex-start" }}
        onClick={() => {
          if (request === null) return;
          void call.run(() => changes.join(request)).then((done) => { if (done) setSeat(EMPTY_SEAT); });
        }}
      >
        {t("council.participants.add")}
      </Button>
      <CouncilProblem error={call.error} />
    </Stack>
  );
};

/** What the owner says to the council: to everyone, a group or one participant, with one of the owner's actions. */
const Composer = ({ detail, changes }: Readonly<{ detail: CouncilDetail; changes: Changes }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const [text, setText] = useState("");
  const [picked, setPicked] = useState<string[]>([]);
  const call = useCouncilCall("council.message");
  const stop = useCouncilCall("council.stop");
  const present = detail.participants.filter(isPresent);
  const recipients = [
    { group: t("council.composer.participants"), items: present.map((participant) => ({ value: participantRecipient(participant.id), label: participant.label })) },
    { group: t("council.composer.groups"), items: groupsOf(detail.participants).map((name) => ({ value: groupRecipient(name), label: name })) },
  ].filter((group) => group.items.length > 0);
  const busy = detail.council.busy;
  return (
    <Stack gap="xs" data-testid="council-composer">
      <Textarea
        label={t("council.composer.label")}
        description={t("council.composer.hint")}
        value={text}
        onChange={(event) => { setText(event.currentTarget.value); }}
        autosize
        minRows={3}
      />
      <MultiSelect label={t("council.composer.to")} placeholder={picked.length === 0 ? t("council.composer.toAll") : undefined} data={recipients} value={picked} onChange={setPicked} clearable searchable />
      <Group gap="xs">
        {ACTION_ORDER.map((action) => (
          <Button
            key={action}
            size="xs"
            variant={action === COUNCIL_ACTIONS.ask ? "filled" : "light"}
            disabled={text.trim() === "" || busy}
            loading={call.pending}
            onClick={() => {
              void call.run(() => changes.message(text.trim(), action, picked)).then((done) => {
                if (done) setText("");
              });
            }}
          >
            {t(`council.actions.${action}`)}
          </Button>
        ))}
        {busy && (
          <Button size="xs" color="red" variant="light" leftSection={<IconPlayerStop size={14} />} loading={stop.pending} onClick={() => { void stop.run(changes.stop); }}>
            {t("council.composer.stop")}
          </Button>
        )}
      </Group>
      {busy && <Text size="xs" c="dimmed">{t("council.composer.busy")}</Text>}
      <CouncilProblem error={call.error ?? stop.error} />
    </Stack>
  );
};

/** The council's actions for the assistant, the same changes the screen's own controls make. */
const useCouncilActions = (detail: CouncilDetail | undefined, changes: Changes) => {
  const ids = detail?.participants.filter(isPresent).map((participant) => participant.id) ?? [];
  const questions = detail?.entries.flatMap((entry) => (entry.kind === COUNCIL_ENTRY_KINDS.asked ? [entry.question] : [])) ?? [];
  const id = detail?.council.id ?? "";
  const known = detail !== undefined;
  const participantArg = { type: "string" as const, enum: ids.length === 0 ? [""] : ids, description: "The participant's id." };
  const write = ACTION_KINDS.write;

  useAction(
    () => ({
      descriptor: {
        key: "council.message",
        kind: write,
        description: "Say something to the open council with one of the owner's actions: ask, challenge, verify independently, compare answers, or apply to the plan. Without `to`, the `@names` in the text decide (`@all`, a label, a group) and a text naming nobody reaches everyone.",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: {
            text: { type: "string" },
            action: { type: "string", enum: Object.values(COUNCIL_ACTIONS) },
            to: { type: "array", items: { type: "string" }, description: "Participants or groups by id or label." },
          },
          required: ["text"],
          additionalProperties: false,
        },
      },
      isAvailable: () => known,
      run: (args) => changes.messageTo(requiredText(args, "text"), actionOf(args.action), optionalTexts(args, "to")),
    }),
    [id, known],
  );

  useAction(
    () => ({
      descriptor: {
        key: "council.join",
        kind: write,
        description: "Seat another participant in the open council while the discussion goes on.",
        arguments: NO_ARGUMENTS,
        jsonSchema: PARTICIPANT_SCHEMA,
      },
      isAvailable: () => known,
      run: (args) => changes.join(participantArgument(args, "participant")),
    }),
    [id, known],
  );

  useAction(
    () => ({
      descriptor: {
        key: "council.leave",
        kind: write,
        description: "Take a participant out of the open council; what it said stays in the record.",
        arguments: { type: "object", properties: { participant: participantArg }, required: ["participant"], additionalProperties: false },
      },
      isAvailable: () => ids.length > 0,
      run: (args) => changes.leave(requiredText(args, "participant")),
    }),
    [id, ids.join("|")],
  );

  useAction(
    () => ({
      descriptor: {
        key: "council.participant",
        kind: write,
        description: "Change one participant of the open council: its label, its groups, or what it is told (null follows the council).",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: {
            participant: { type: "string", enum: ids, description: "The participant's id." },
            label: { type: "string" },
            groups: { type: "array", items: { type: "string" } },
            context: { type: ["string", "null"], enum: [...Object.values(COUNCIL_CONTEXTS), null] },
          },
          required: ["participant"],
          additionalProperties: false,
        },
      },
      isAvailable: () => ids.length > 0,
      run: (args) => changes.participant(requiredText(args, "participant"), participantChangeArgument(args)),
    }),
    [id, ids.join("|")],
  );

  useAction(
    () => ({
      descriptor: {
        key: "council.character",
        kind: write,
        description: "Choose the character one participant of the open council acts as, for it alone; an empty character clears it so the project's or the person's choice applies. Its seat stays as it is.",
        arguments: {
          type: "object",
          properties: { participant: participantArg, character: { type: "string", description: "The character's id; empty clears the participant's own choice." } },
          required: ["participant", "character"],
          additionalProperties: false,
        },
      },
      isAvailable: () => ids.length > 0,
      run: (args) => changes.character(requiredText(args, "participant"), typeof args.character === "string" && args.character !== "" ? args.character : null),
    }),
    [id, ids.join("|")],
  );

  useAction(
    () => ({
      descriptor: {
        key: "council.settings",
        kind: write,
        description: "Change the open council's settings; only the settings named change, and the council names a field it refuses.",
        arguments: NO_ARGUMENTS,
        jsonSchema: SETTINGS_SCHEMA,
      },
      isAvailable: () => known,
      run: (args) => changes.settings(settingsArgument(args, "the settings")),
    }),
    [id, known],
  );

  useAction(
    () => ({
      descriptor: {
        key: "council.decide",
        kind: write,
        description: "Record the owner's decision on one of the open council's questions, with every participant's position.",
        arguments: {
          type: "object",
          properties: { question: { type: "number", minimum: 1, description: `The question's number; asked so far: ${questions.join(", ")}.` }, text: { type: "string", description: "The decision, in the owner's words." } },
          required: ["question", "text"],
          additionalProperties: false,
        },
      },
      isAvailable: () => questions.length > 0,
      run: (args) => changes.decide(numberOf(args, "question"), requiredText(args, "text")),
    }),
    [id, questions.join("|")],
  );

  useAction(
    () => ({
      descriptor: { key: "council.stop", kind: write, description: "Stop the round going on in the open council.", arguments: NO_ARGUMENTS },
      isAvailable: () => detail?.council.busy === true,
      run: () => changes.stop(),
    }),
    [id, detail?.council.busy],
  );
};

/** One planning council: who sits in it, what was said and done, its settings, and what the owner says and decides. */
export const CouncilPage = () => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { projectId = "", planKey = "", councilId = "" } = useParams();
  const council = useCouncil(councilId);
  const plan = usePlan(projectId, planKey);
  const projectTrail = useProjectTrail(projectId, "plans");
  const trail = [...projectTrail, { label: plan.data?.plan.name ?? planKey, to: planPagePath(projectId, planKey) }];
  const changes = useCouncilChanges(projectId, councilId);
  const settingsCall = useCouncilCall("council.settings");
  useCouncilActions(council.data, changes);
  const detail = council.data;
  const groups = detail === undefined ? [] : groupsOf(detail.participants);
  return (
    <QueryState isPending={council.isPending} error={council.error} hasData={detail !== undefined} onRetry={() => void council.refetch()}>
      {detail !== undefined && (
        <Stack gap="lg">
          <PageHeading name={detail.council.title} trail={trail} status={detail.council.busy ? <Badge variant="light" color="blue">{t("council.busy")}</Badge> : undefined} />
          <Section title={t("council.participants.label")}>
            <Stack gap="xs">
              {detail.participants.map((participant) => (
                <ParticipantRow key={`${participant.id}-${participant.label}`} projectId={projectId} participant={participant} groups={groups} changes={changes} />
              ))}
              <JoinForm projectId={projectId} groups={groups} changes={changes} />
            </Stack>
          </Section>
          <Section title={t("council.discussion")}>
            <Stack gap="md">
              <CouncilEntries entries={detail.entries} participants={detail.participants} onDecide={changes.decide} />
              <Composer detail={detail} changes={changes} />
            </Stack>
          </Section>
          <Section title={t("council.settings.label")}>
            <Stack gap="xs">
              {detail.planRevision !== null && <Text size="xs" c="dimmed">{t("council.revision", { revision: detail.planRevision })}</Text>}
              <CouncilSettingsForm
                value={detail.settings}
                participants={detail.participants}
                capacity={detail.capacity}
                onChange={(change) => { void settingsCall.run(() => changes.settings(change)); }}
              />
              <CouncilProblem error={settingsCall.error} />
            </Stack>
          </Section>
        </Stack>
      )}
    </QueryState>
  );
};
