import type { CouncilAction, CouncilDetail, CouncilParticipant } from "@contracts/council";
import { COUNCIL_ACTIONS, COUNCIL_CONTEXTS } from "@contracts/council";
import { CHARACTER_SCOPES } from "@contracts/characters";
import { SESSION_PURPOSES } from "@contracts/chat";
import { NAMESPACES } from "@core/constants";
import { Badge, Button, Group, Paper, Select, Stack, TagsInput, Text, Textarea, TextInput } from "@mantine/core";
import { useAgentTitle } from "@shared/agents/use-agents";
import { CharacterPicker, EffectiveCharacterTag, usePlainView } from "@shared/characters/characters";
import { useChatPanel } from "@shared/chat/panel";
import { useFormat } from "@shared/format";
import { useProjectTrail } from "@shared/projects/project-trail";
import { PageHeading } from "@shared/ui/PageActions";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import surfaces from "@shared/ui/surfaces.module.css";
import { IconMessages, IconPencil, IconPlayerStop, IconPlus, IconUserMinus } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useParams } from "react-router";
import { planPagePath } from "../paths";
import { useCouncil } from "./api";
import { CouncilEntries } from "./CouncilEntries";
import { CouncilSettingsForm } from "./CouncilSettingsForm";
import { EMPTY_SEAT, groupsOf, isPresent, oneOf, participantRequestOf, type SeatDraft } from "./requests";
import { RecipientPicker } from "./RecipientPicker";
import { SeatFields } from "./SeatFields";
import { CouncilProblem } from "./CouncilProblem";
import { usePendingCall } from "@shared/hooks/use-pending-call";
import { type Changes, useCouncilChanges } from "./use-council-changes";
import { useCouncilActions } from "./use-council-actions";

const STATE_COLOURS = { idle: "gray", answering: "blue", stopped: "red", left: "gray" } as const;

/** The owner's buttons, in the order they are offered; each sends the message with its action. */
const ACTION_ORDER: readonly CouncilAction[] = [COUNCIL_ACTIONS.ask, COUNCIL_ACTIONS.challenge, COUNCIL_ACTIONS.verify, COUNCIL_ACTIONS.compare, COUNCIL_ACTIONS.apply];

/** One participant: its seat, where it stands, its usage and its conversation; what the owner can change about it opens on demand, so the discussion stays near. */
const ParticipantRow = ({ projectId, participant, groups, changes, changing, onChanging }: Readonly<{
  projectId: string;
  participant: CouncilParticipant;
  groups: readonly string[];
  changes: Changes;
  /** Whether its fields are open; kept by the page, since a new label draws the row again. */
  changing: boolean;
  onChanging: (open: boolean) => void;
}>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const title = useAgentTitle();
  const format = useFormat();
  const panel = useChatPanel();
  const call = usePendingCall("council.participant");
  const characterCall = usePendingCall("council.character");
  const plain = usePlainView();
  const [label, setLabel] = useState(participant.label);
  const present = isPresent(participant);
  const changePress = changing ? tCommon("actions.close") : t("changeRoles");
  const seat = [title(participant.seat.host), participant.seat.connection, participant.seat.model, participant.seat.effort].filter((part): part is string => part !== null && part !== "").join(" · ");
  const placed = [
    ...(participant.groups.length === 0 ? [] : [t("council.participants.inGroups", { groups: participant.groups.join(", ") })]),
    ...(participant.context === null ? [] : [t("council.participants.told", { what: t(`council.settings.contexts.${participant.context}`) })]),
  ];
  const commitLabel = () => {
    const next = label.trim();
    if (next === "" || next === participant.label) return;
    void call.run(() => changes.participant(participant.id, { label: next }));
  };
  return (
    <Paper p="sm" radius="md" className={surfaces.solid} data-testid="council-participant" data-participant={participant.id} style={{ opacity: present ? 1 : 0.6 }}>
      <Stack gap="xs">
        <Stack gap={2}>
          <Group justify="space-between" wrap="nowrap" align="flex-start">
            <Text fw={600} size="sm" style={{ minInlineSize: 0, overflowWrap: "anywhere" }}>
              {participant.label}
            </Text>
            <Group gap={6} wrap="nowrap" style={{ flex: "none" }}>
              {participant.edits && <Badge variant="light" color="violet">{t("council.participants.edits")}</Badge>}
              <Badge variant="light" color={STATE_COLOURS[participant.state]}>
                {t(`council.participants.states.${participant.state}`)}
              </Badge>
            </Group>
          </Group>
          <Text size="xs" c="dimmed" style={{ overflowWrap: "anywhere" }}>
            {seat}
          </Text>
          {placed.length > 0 && <Text size="xs" c="dimmed" style={{ overflowWrap: "anywhere" }}>{placed.join(" · ")}</Text>}
        </Stack>
        <Group gap="xs" wrap="wrap">
          {!plain && <EffectiveCharacterTag effective={participant.character} />}
          <Text size="xs" data-testid="council-usage">
            {participant.usedTokens === null ? t("council.participants.noUsage") : t("council.participants.usage", { tokens: format.number(participant.usedTokens) })}
          </Text>
        </Group>
        <Group gap="xs">
          <Button size="compact-xs" variant="light" leftSection={<IconMessages size={14} />} onClick={() => { panel.open({ sessionId: participant.sessionId, purpose: SESSION_PURPOSES.plan, projectId }); }}>
            {t("council.participants.open")}
          </Button>
          {present && (
            <Button
              size="compact-xs"
              variant="subtle"
              leftSection={<IconPencil size={14} />}
              aria-expanded={changing}
              aria-label={`${changePress}: ${participant.label}`}
              onClick={() => { onChanging(!changing); }}
            >
              {changePress}
            </Button>
          )}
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
        {present && changing && (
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
        {present && changing && !plain && (
          <CharacterPicker
            effective={participant.character}
            scope={CHARACTER_SCOPES.participant}
            label={t("council.participants.characterOf", { label: participant.label })}
            place={participant.label}
            busy={characterCall.pending}
            onChoose={(character) => { void characterCall.run(() => changes.character(participant.id, character)); }}
          />
        )}
        <CouncilProblem error={characterCall.error} />
        <CouncilProblem error={call.error} />
      </Stack>
    </Paper>
  );
};

/** A new participant, seated while the discussion goes on; its fields open on demand, so the discussion stays near. */
const JoinForm = ({ projectId, groups, changes }: Readonly<{ projectId: string; groups: readonly string[]; changes: Changes }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const [adding, setAdding] = useState(false);
  const [seat, setSeat] = useState<SeatDraft>(EMPTY_SEAT);
  const call = usePendingCall("council.join");
  const request = participantRequestOf(seat);
  if (!adding) {
    return (
      <Button size="xs" variant="light" leftSection={<IconPlus size={14} />} style={{ alignSelf: "flex-start" }} onClick={() => { setAdding(true); }}>
        {t("council.start.addSeat")}
      </Button>
    );
  }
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
          void call.run(() => changes.join(request)).then((done) => {
            if (!done) return;
            setSeat(EMPTY_SEAT);
            setAdding(false);
          });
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
  const call = usePendingCall("council.message");
  const stop = usePendingCall("council.stop");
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
      <RecipientPicker participants={detail.participants} groups label={t("council.composer.to")} placeholder={t("council.composer.toAll")} value={picked} onChange={setPicked} />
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

/** One planning council: who sits in it, what was said and done, its settings, and what the owner says and decides. */
export const CouncilPage = () => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { projectId = "", planKey = "", councilId = "" } = useParams();
  const council = useCouncil(councilId);
  const projectTrail = useProjectTrail(projectId, "plans");
  const changes = useCouncilChanges(projectId, councilId);
  const settingsCall = usePendingCall("council.settings");
  const [changing, setChanging] = useState<string | null>(null);
  useCouncilActions(council.data, changes);
  const detail = council.data;
  const groups = detail === undefined ? [] : groupsOf(detail.participants);
  return (
    <QueryState isPending={council.isPending} error={council.error} hasData={detail !== undefined} onRetry={() => void council.refetch()}>
      {detail !== undefined && (
        <Stack gap="lg">
          <PageHeading name={t("council.label")} trail={[...projectTrail, { label: detail.council.title, to: planPagePath(projectId, planKey) }]} status={detail.council.busy ? <Badge variant="light" color="blue">{t("council.busy")}</Badge> : undefined} />
          <Section title={t("council.participants.label")}>
            <Stack gap="xs">
              {detail.participants.map((participant) => (
                <ParticipantRow
                  key={`${participant.id}-${participant.label}`}
                  projectId={projectId}
                  participant={participant}
                  groups={groups}
                  changes={changes}
                  changing={changing === participant.id}
                  onChanging={(open) => { setChanging(open ? participant.id : null); }}
                />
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
