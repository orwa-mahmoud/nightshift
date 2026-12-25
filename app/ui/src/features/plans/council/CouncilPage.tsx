import { useOpenerFocus } from "@shared/hooks/use-return-focus";
import type { CouncilAction, CouncilDetail, CouncilParticipant, ParticipantChange } from "@contracts/council";
import { COUNCIL_ACTIONS, COUNCIL_CONTEXTS } from "@contracts/council";
import { CHARACTER_SCOPES } from "@contracts/characters";
import { NAMESPACES } from "@core/constants";
import { leftToSend } from "@core/left-to-send";
import { Alert, Badge, Button, Group, Paper, Select, Stack, Text, Textarea, TextInput } from "@mantine/core";
import { seatFrom } from "@shared/agents/seat-from";
import { useWaitingSessions, WAITS_COLOR } from "@shared/approval/asks";
import { useSeatName } from "@shared/agents/use-seat-name";
import { CharacterPicker, EffectiveCharacterTag, usePlainView } from "@shared/characters/characters";
import { useUnsent } from "@shared/chat/use-unsent";
import { useFormat } from "@shared/format";
import { isComposing } from "@shared/hooks/composing";
import { useProjectTrail } from "@shared/projects/project-trail";
import { ConfirmButton } from "@shared/ui/ConfirmButton";
import { PageHeading } from "@shared/ui/PageActions";
import { freshPage } from "@shared/ui/fresh-page";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import surfaces from "@shared/ui/surfaces.module.css";
import { useClearButton } from "@shared/ui/use-clear-button";
import { IconPencil, IconPlayerStop, IconPlus, IconUserMinus } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useParams } from "react-router";
import { planPagePath } from "../paths";
import { useCouncil } from "./api";
import { CouncilEntries } from "./CouncilEntries";
import { CouncilGone } from "./CouncilGone";
import { CouncilSettingsForm } from "./CouncilSettingsForm";
import { GroupsField } from "./GroupsField";
import { OpenConversation } from "./OpenConversation";
import { EMPTY_SEAT, groupsOf, isPresent, oneOf, participantRequestOf, reachesEditor, stillThere, type SeatDraft } from "./requests";
import { RecipientPicker } from "./RecipientPicker";
import { SeatFields } from "./SeatFields";
import { CouncilProblem } from "./CouncilProblem";
import { isNotThere } from "@shared/api/client";
import { useAskedChanges } from "@shared/hooks/use-asked-changes";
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
  const { t: tApproval } = useTranslation(NAMESPACES.approval);
  const nameOf = useSeatName(projectId);
  const waits = useWaitingSessions().includes(participant.sessionId);
  const format = useFormat();
  const call = usePendingCall("council.participant");
  const own = useAskedChanges("council.participant", participant.sessionId, (change: ParticipantChange) => changes.participant(participant.id, change));
  const characterCall = usePendingCall("council.character");
  const plain = usePlainView();
  const [label, setLabel] = useState(participant.label);
  const present = isPresent(participant);
  const changePress = changing ? tCommon("actions.close") : t("changeRoles");
  const contextField = t("council.participants.contextOf", { label: participant.label });
  const clearContext = useClearButton({ "aria-label": contextField });
  const placed = [
    ...(participant.groups.length === 0 ? [] : [t("council.participants.inGroups", { groups: format.names(participant.groups) })]),
    ...(participant.context === null ? [] : [t("council.participants.told", { what: t(`council.settings.contexts.${participant.context}`) })]),
  ];
  const commitLabel = () => {
    const next = label.trim();
    if (next === "" || next === participant.label) return;
    void own.change({ label: next });
  };
  return (
    <Paper p="sm" radius="md" className={surfaces.solid} data-testid="council-participant" data-participant={participant.id} style={{ opacity: present ? 1 : 0.6 }}>
      <Stack gap="xs">
        <Stack gap={2}>
          <Group justify="space-between" gap="xs" align="flex-start">
            <Text fw={600} size="sm" dir="auto" style={{ minInlineSize: 0, overflowWrap: "anywhere" }}>
              {participant.label}
            </Text>
            <Group gap={6} wrap="nowrap" style={{ flex: "none" }}>
              {participant.edits && <Badge variant="light" color="violet">{t("council.participants.edits")}</Badge>}
              <Badge variant={waits ? "filled" : "light"} color={waits ? WAITS_COLOR : STATE_COLOURS[participant.state]}>
                {waits ? tApproval("notice.mark") : t(`council.participants.states.${participant.state}`)}
              </Badge>
            </Group>
          </Group>
          <Text size="xs" c="dimmed" style={{ overflowWrap: "anywhere" }}>
            {nameOf(seatFrom(participant.seat))}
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
          <OpenConversation projectId={projectId} participant={participant} />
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
            <ConfirmButton
              size="compact-xs"
              variant="subtle"
              leftSection={<IconUserMinus size={14} />}
              aria-label={t("council.participants.leaveOf", { label: participant.label })}
              label={t("council.participants.leave")}
              title={t("council.participants.leaveTitle", { label: participant.label })}
              body={t("council.participants.leaveBody")}
              onConfirm={() => { void call.run(() => changes.leave(participant.id)); }}
            />
          )}
        </Group>
        {present && changing && (
          <Group align="flex-start" gap="xs">
            <TextInput
              label={t("council.seat.label")}
              aria-label={t("council.participants.labelOf", { label: participant.label })}
              value={label}
              onChange={(event) => { setLabel(event.currentTarget.value); }}
              onBlur={commitLabel}
              onKeyDown={(event) => { if (event.key === "Enter" && !isComposing(event.nativeEvent)) commitLabel(); }}
              error={label.trim() === "" ? t("council.participants.labelNeeded") : undefined}
              dir="auto"
              autoFocus
              style={{ flex: 1, minInlineSize: 120 }}
            />
            <GroupsField
              aria-label={t("council.participants.groupsOf", { label: participant.label })}
              groups={groups}
              value={own.asked.groups ?? participant.groups}
              onChange={(next) => { void own.change({ groups: next }); }}
              style={{ flex: 1, minInlineSize: 140 }}
            />
            <Select
              label={t("council.seat.context")}
              aria-label={contextField}
              placeholder={t("council.followsCouncil")}
              data={Object.values(COUNCIL_CONTEXTS).map((value) => ({ value, label: t(`council.settings.contexts.${value}`) }))}
              value={participant.context}
              onChange={(next) => { void own.change({ context: oneOf(Object.values(COUNCIL_CONTEXTS), next) }); }}
              clearable
              clearButtonProps={clearContext}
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
        <CouncilProblem error={own.error} />
        <CouncilProblem error={call.error} />
      </Stack>
    </Paper>
  );
};

/** A new participant, seated while the discussion goes on; its fields open on demand, so the discussion stays near. */
const JoinForm = ({ projectId, groups, changes }: Readonly<{ projectId: string; groups: readonly string[]; changes: Changes }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const [adding, setAdding] = useState(false);
  const addButton = useOpenerFocus(adding);
  const [seat, setSeat] = useState<SeatDraft>(EMPTY_SEAT);
  const call = usePendingCall("council.join");
  const request = participantRequestOf(seat);
  if (!adding) {
    return (
      <Button ref={addButton} size="xs" variant="light" leftSection={<IconPlus size={14} />} style={{ alignSelf: "flex-start" }} onClick={() => { setAdding(true); }}>
        {t("council.start.addSeat")}
      </Button>
    );
  }
  return (
    <Stack gap="xs" data-testid="council-join">
      <SeatFields projectId={projectId} seat={seat} groups={groups} name={t("council.participants.newSeat")} onChange={setSeat} isFirst />
      <Group gap="xs">
        <Button
          size="xs"
          variant="light"
          disabled={request === null}
          loading={call.pending}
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
        {/* What was filled in stays for the next time the form opens. */}
        <Button size="xs" variant="subtle" onClick={() => { setAdding(false); }}>
          {tCommon("actions.cancel")}
        </Button>
        {request === null && (
          <Text size="xs" c="dimmed">
            {t("council.start.pickEach")}
          </Text>
        )}
      </Group>
      <CouncilProblem error={call.error} />
    </Stack>
  );
};

/** What the owner says to the council: to everyone, a group or one participant, with one of the owner's actions. What is written stays until it is sent. */
const Composer = ({ detail, changes }: Readonly<{ detail: CouncilDetail; changes: Changes }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const [text, setText] = useUnsent(`council.${detail.council.id}`);
  const [picked, setPicked] = useState<string[]>([]);
  /** The action whose button was pressed last. */
  const [sending, setSending] = useState<CouncilAction | null>(null);
  const call = usePendingCall("council.message");
  const stop = usePendingCall("council.stop");
  const busy = detail.council.busy;
  const to = stillThere(picked, detail.participants);
  /** Why nothing can be sent now. */
  const blocked = (): string | null => {
    if (busy) return t("council.composer.busy");
    if (!detail.participants.some(isPresent)) return t("council.composer.nobody");
    return text.trim() === "" ? t("council.composer.writeFirst") : null;
  };
  const why = blocked();
  const canApply = reachesEditor(to, detail.participants);
  const send = (action: CouncilAction) => {
    setSending(action);
    void call.run(() => changes.message(text.trim(), action, to)).then((done) => {
      if (done) setText((now) => leftToSend(now, text));
    });
  };
  return (
    <Stack gap="xs" data-testid="council-composer">
      <Textarea
        label={t("council.composer.label")}
        description={t("council.composer.hint")}
        value={text}
        onChange={(event) => { setText(event.currentTarget.value); }}
        autosize
        minRows={3}
        dir="auto"
      />
      <RecipientPicker participants={detail.participants} groups label={t("council.composer.to")} placeholder={t("council.composer.toAll")} value={to} onChange={setPicked} />
      <Group gap="xs">
        {ACTION_ORDER.map((action) => (
          <Button
            key={action}
            size="xs"
            variant={action === COUNCIL_ACTIONS.ask ? "filled" : "light"}
            disabled={why !== null || (action === COUNCIL_ACTIONS.apply && !canApply) || (call.pending && sending !== action)}
            loading={call.pending && sending === action}
            onClick={() => { send(action); }}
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
      {(why !== null || !canApply) && <Text size="xs" c="dimmed">{why ?? t("council.composer.noEditor")}</Text>}
      <CouncilProblem error={call.error ?? stop.error} />
    </Stack>
  );
};

/** One planning council: who sits in it, what was said and done, its settings, and what the owner says and decides. */
const OneCouncil = () => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { projectId = "", planKey = "", councilId = "" } = useParams();
  const council = useCouncil(councilId);
  const projectTrail = useProjectTrail(projectId, "plans");
  const changes = useCouncilChanges(projectId, councilId);
  const settings = useAskedChanges("council.settings", councilId, changes.settings);
  const [changing, setChanging] = useState<string | null>(null);
  useCouncilActions(council.data, changes);
  const detail = council.data;
  const groups = detail === undefined ? [] : groupsOf(detail.participants);
  // A plan that no longer waits has no page to go back to.
  const planWaits = detail !== undefined && detail.planRevision !== null;
  if (isNotThere(council.error)) return <CouncilGone projectId={projectId} planKey={planKey} />;
  return (
    <QueryState isPending={council.isPending} error={council.error} hasData={detail !== undefined} onRetry={() => void council.refetch()}>
      {detail !== undefined && (
        <Stack gap="lg">
          <PageHeading name={t("council.label")} trail={[...projectTrail, ...(planWaits ? [{ label: detail.council.title, to: planPagePath(projectId, planKey) }] : [])]} status={detail.council.busy ? <Badge variant="light" color="blue">{t("council.busy")}</Badge> : undefined} />
          {!planWaits && (
            <Alert color="gray" variant="light" role="status" data-testid="council-plan-gone">
              {t("council.planGone", { title: detail.council.title })}
            </Alert>
          )}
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
              <CouncilEntries projectId={projectId} entries={detail.entries} participants={detail.participants} {...(planWaits ? { onDecide: changes.decide } : {})} />
              <Composer detail={detail} changes={changes} />
            </Stack>
          </Section>
          <Section title={t("council.settings.label")}>
            <Stack gap="xs">
              <CouncilSettingsForm
                value={{ ...detail.settings, ...settings.asked }}
                participants={detail.participants}
                capacity={detail.capacity}
                onChange={(change) => { void settings.change(change); }}
              />
              <CouncilProblem error={settings.error} />
            </Stack>
          </Section>
        </Stack>
      )}
    </QueryState>
  );
};

/** The page of the council the address names. */
export const CouncilPage = freshPage(OneCouncil);
