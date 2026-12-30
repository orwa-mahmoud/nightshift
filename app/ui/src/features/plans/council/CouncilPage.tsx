import { useOpenerFocus } from "@shared/hooks/use-return-focus";
import type { CouncilAction, CouncilContext, CouncilDetail, CouncilParticipant, ParticipantChange } from "@contracts/council";
import { COUNCIL_ACTIONS } from "@contracts/council";
import { CHARACTER_SCOPES } from "@contracts/characters";
import { NAMESPACES } from "@core/constants";
import { leftToSend } from "@core/left-to-send";
import { Alert, Badge, Button, Chip, Group, Input, Paper, Stack, Text, Textarea, TextInput } from "@mantine/core";
import { HostMark } from "@shared/agents/HostMark";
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
import { IconPencil, IconPlayerStop, IconPlus, IconSend, IconUserMinus } from "@tabler/icons-react";
import { useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { useParams } from "react-router";
import { Fold } from "../Fold";
import { planPagePath } from "../paths";
import { useCouncil } from "./api";
import { ContextField } from "./ContextField";
import styles from "./council.module.css";
import { CouncilEntries } from "./CouncilEntries";
import { CouncilGone } from "./CouncilGone";
import { CouncilSettingsForm } from "./CouncilSettingsForm";
import { GroupsField } from "./GroupsField";
import { OpenConversation } from "./OpenConversation";
import { EMPTY_SEAT, groupsOf, isPresent, oneOf, participantRequestOf, reachesEditor, stillThere, type SeatDraft } from "./requests";
import { RecipientPicker } from "./RecipientPicker";
import { SeatFields } from "./SeatFields";
import { SettingsSummary } from "./SettingsSummary";
import { CouncilProblem } from "./CouncilProblem";
import { isNotThere } from "@shared/api/client";
import { useAskedChanges } from "@shared/hooks/use-asked-changes";
import { usePendingCall } from "@shared/hooks/use-pending-call";
import { type Changes, useCouncilChanges } from "./use-council-changes";
import { useCouncilActions } from "./use-council-actions";

const STATE_COLOURS = { idle: "gray", answering: "blue", stopped: "red", left: "gray" } as const;

/** What the owner can ask for, in the order it is offered. */
const ACTION_ORDER: readonly CouncilAction[] = [COUNCIL_ACTIONS.ask, COUNCIL_ACTIONS.challenge, COUNCIL_ACTIONS.verify, COUNCIL_ACTIONS.compare, COUNCIL_ACTIONS.apply];

/** One participant: its seat, where it stands, its usage and its conversation; what the owner can change about it opens on demand, so the discussion stays near. */
const ParticipantRow = ({ projectId, participant, groups, context, changes, changing, onChanging }: Readonly<{
  projectId: string;
  participant: CouncilParticipant;
  groups: readonly string[];
  /** What the council's setting has a participant read. */
  context: CouncilContext;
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
  const placed = [
    ...(participant.groups.length === 0 ? [] : [t("council.participants.inGroups", { groups: format.names(participant.groups) })]),
    ...(participant.context === null ? [] : [t("council.participants.reads", { what: t(`council.settings.contexts.${participant.context}`) })]),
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
          <Group gap={6} wrap="nowrap" align="flex-start">
            <HostMark host={participant.seat.host} />
            <Text fw={600} size="sm" dir="auto" style={{ minInlineSize: 0, overflowWrap: "anywhere" }}>
              {participant.label}
            </Text>
          </Group>
          <Text size="xs" c="dimmed" style={{ overflowWrap: "anywhere" }}>
            {nameOf(seatFrom(participant.seat))}
          </Text>
          {placed.length > 0 && <Text size="xs" c="dimmed" style={{ overflowWrap: "anywhere" }}>{placed.join(" · ")}</Text>}
        </Stack>
        <Group gap={6}>
          <Badge variant={waits ? "filled" : "light"} color={waits ? WAITS_COLOR : STATE_COLOURS[participant.state]}>
            {waits ? tApproval("notice.mark") : t(`council.participants.states.${participant.state}`)}
          </Badge>
          {participant.edits && <Badge variant="light" color="violet">{t("council.participants.edits")}</Badge>}
        </Group>
        <Group gap="xs" wrap="wrap">
          {!plain && <EffectiveCharacterTag effective={participant.character} />}
          <Text size="xs" data-testid="council-usage">
            {participant.usedTokens === null ? t("council.participants.noUsage") : t("council.participants.usage", { tokens: format.number(participant.usedTokens) })}
          </Text>
        </Group>
        <Group gap={4}>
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
          <Stack gap="sm">
            <TextInput
              label={t("council.seat.label")}
              description={t("council.seat.labelHint")}
              aria-label={t("council.participants.labelOf", { label: participant.label })}
              value={label}
              onChange={(event) => { setLabel(event.currentTarget.value); }}
              onBlur={commitLabel}
              onKeyDown={(event) => { if (event.key === "Enter" && !isComposing(event.nativeEvent)) commitLabel(); }}
              error={label.trim() === "" ? t("council.participants.labelNeeded") : undefined}
              dir="auto"
              autoFocus
            />
            {!plain && (
              <Input.Wrapper label={t("council.seat.character")} description={t("council.seat.characterHint")} labelElement="div">
                <CharacterPicker
                  effective={participant.character}
                  scope={CHARACTER_SCOPES.participant}
                  label={t("council.participants.characterOf", { label: participant.label })}
                  place={participant.label}
                  busy={characterCall.pending}
                  onChoose={(character) => { void characterCall.run(() => changes.character(participant.id, character)); }}
                />
              </Input.Wrapper>
            )}
            <ContextField
              aria-label={t("council.participants.contextOf", { label: participant.label })}
              value={participant.context}
              council={context}
              onChange={(next) => { void own.change({ context: next }); }}
            />
            <GroupsField
              aria-label={t("council.participants.groupsOf", { label: participant.label })}
              groups={groups}
              value={own.asked.groups ?? participant.groups}
              onChange={(next) => { void own.change({ groups: next }); }}
            />
          </Stack>
        )}
        <CouncilProblem error={characterCall.error} />
        <CouncilProblem error={own.error} />
        <CouncilProblem error={call.error} />
      </Stack>
    </Paper>
  );
};

/** A new participant, seated while the discussion goes on; its fields open on demand, so the discussion stays near. */
const JoinForm = ({ projectId, groups, context, changes }: Readonly<{ projectId: string; groups: readonly string[]; context: CouncilContext; changes: Changes }>) => {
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
      <SeatFields projectId={projectId} seat={seat} groups={groups} context={context} name={t("council.participants.newSeat")} onChange={setSeat} isFirst />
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
  const [action, setAction] = useState<CouncilAction>(COUNCIL_ACTIONS.ask);
  const about = useId();
  const call = usePendingCall("council.message");
  const stop = usePendingCall("council.stop");
  const busy = detail.council.busy;
  const to = stillThere(picked, detail.participants);
  /** Why nothing can be sent now. */
  const blocked = (): string | null => {
    if (busy) return t("council.composer.busy");
    if (!detail.participants.some(isPresent)) return t("council.composer.nobody");
    if (action === COUNCIL_ACTIONS.apply && !reachesEditor(to, detail.participants)) return t("council.composer.noEditor");
    return text.trim() === "" ? t("council.composer.writeFirst") : null;
  };
  const why = blocked();
  const send = () => {
    void call.run(() => changes.message(text.trim(), action, to)).then((done) => {
      if (!done) return;
      setText((now) => leftToSend(now, text));
      setAction(COUNCIL_ACTIONS.ask);
    });
  };
  return (
    <Stack gap="sm" data-testid="council-composer">
      <Textarea
        label={t("council.composer.label")}
        description={t("council.composer.hint")}
        value={text}
        onChange={(event) => { setText(event.currentTarget.value); }}
        autosize
        minRows={3}
        dir="auto"
      />
      <Input.Wrapper label={t("council.composer.want")} labelElement="div">
        <Stack gap={4}>
          <Chip.Group value={action} onChange={(next) => { setAction(oneOf(ACTION_ORDER, next) ?? COUNCIL_ACTIONS.ask); }}>
            <Group gap={6} role="group" aria-label={t("council.composer.want")} aria-describedby={about}>
              {ACTION_ORDER.map((each) => (
                <Chip key={each} value={each} size="sm" variant="light">
                  {t(`council.actions.${each}`)}
                </Chip>
              ))}
            </Group>
          </Chip.Group>
          <Text id={about} size="xs" c="dimmed" aria-live="polite">
            {t(`council.actionsAbout.${action}`)}
          </Text>
        </Stack>
      </Input.Wrapper>
      <RecipientPicker participants={detail.participants} groups label={t("council.composer.to")} placeholder={t("council.composer.toAll")} value={to} onChange={setPicked} />
      <Group gap="xs">
        <Button size="sm" leftSection={<IconSend size={16} />} disabled={why !== null} loading={call.pending} onClick={send}>
          {t("council.composer.send")}
        </Button>
        {busy && (
          <Button size="sm" color="red" variant="light" leftSection={<IconPlayerStop size={16} />} loading={stop.pending} onClick={() => { void stop.run(changes.stop); }}>
            {t("council.composer.stop")}
          </Button>
        )}
        {why !== null && <Text size="xs" c="dimmed">{why}</Text>}
      </Group>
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
  /** The settings as the owner last set them, what is still on its way included. */
  const inForce = (council: CouncilDetail) => ({ ...council.settings, ...settings.asked });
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
          <div className={styles.page}>
            <div className={styles.people}>
              <Section title={t("council.participants.label")}>
                <Stack gap="xs">
                  {detail.participants.map((participant) => (
                    <ParticipantRow
                      key={`${participant.id}-${participant.label}`}
                      projectId={projectId}
                      participant={participant}
                      groups={groups}
                      context={inForce(detail).context}
                      changes={changes}
                      changing={changing === participant.id}
                      onChanging={(open) => { setChanging(open ? participant.id : null); }}
                    />
                  ))}
                  <JoinForm projectId={projectId} groups={groups} context={inForce(detail).context} changes={changes} />
                </Stack>
              </Section>
            </div>
            <div className={styles.talk}>
              <Section title={t("council.discussion")}>
                <Stack gap="md">
                  <CouncilEntries projectId={projectId} entries={detail.entries} participants={detail.participants} {...(planWaits ? { onDecide: changes.decide } : {})} />
                  <Composer detail={detail} changes={changes} />
                </Stack>
              </Section>
            </div>
            <div className={styles.works}>
              <Section>
                <Fold label={t("council.settings.label")} says={<SettingsSummary settings={inForce(detail)} />}>
                  <CouncilSettingsForm value={inForce(detail)} participants={detail.participants} capacity={detail.capacity} onChange={(change) => { void settings.change(change); }} />
                </Fold>
                <CouncilProblem error={settings.error} />
              </Section>
            </div>
          </div>
        </Stack>
      )}
    </QueryState>
  );
};

/** The page of the council the address names. */
export const CouncilPage = freshPage(OneCouncil);
