import { useShown } from "@shared/hooks/use-shown";
import type { CouncilSettings, CouncilSettingsChange, CouncilSummary, ParticipantRequest } from "@contracts/council";
import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { toggled, without } from "@core/lists";
import { ActionIcon, Anchor, Badge, Button, Checkbox, Divider, Group, Stack, Text } from "@mantine/core";
import { Dialog } from "@shared/ui/Dialog";
import { DialogFooter } from "@shared/ui/DialogFooter";
import { noted, useSeatAsked } from "@shared/agents/use-seat-asked";
import { useAction } from "@shared/catalog/context";
import { type ClickState, useClicksOn } from "@shared/catalog/use-clicks-on";
import { ConfirmDialog } from "@shared/ui/ConfirmButton";
import { useFormat } from "@shared/format";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { IconPlus, IconTrash } from "@tabler/icons-react";
import { useQueryClient } from "@tanstack/react-query";
import { Fragment, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link, useNavigate } from "react-router";
import { Fold } from "../Fold";
import { councilPagePath } from "../paths";
import { deleteCouncil, refreshCouncil, startCouncil, useCouncils } from "./api";
import { CouncilSettingsForm } from "./CouncilSettingsForm";
import { EMPTY_SEAT, participantRequestOf, participantsArgument, type SeatDraft, seatedAs, settingsArgument } from "./requests";
import { PARTICIPANT_SCHEMA, SETTINGS_SCHEMA } from "./schemas";
import { SeatFields } from "./SeatFields";
import { SettingsSummary } from "./SettingsSummary";
import { CouncilProblem } from "./CouncilProblem";
import { enumOf, requiredTextArgument, textListArgument } from "@shared/catalog/arguments";
import { usePendingCall } from "@shared/hooks/use-pending-call";

const DELETE_KEY = "council.delete";

/** Starts a council and opens it: the one way both a click and the assistant start one. */
const useStartCouncil = (projectId: string, planKey: string) => {
  const navigate = useNavigate();
  const isShown = useShown();
  const queryClient = useQueryClient();
  return async (participants: readonly ParticipantRequest[], settings: CouncilSettingsChange) => {
    const detail = await startCouncil({ projectId, planKey, participants, ...(Object.keys(settings).length === 0 ? {} : { settings }) });
    void refreshCouncil(queryClient, projectId, detail.council.id);
    if (isShown()) void navigate(councilPagePath(projectId, planKey, detail.council.id));
    return detail;
  };
};

/** The seats and settings a council starts with; it can grow, shrink and change after it starts. */
const StartCouncilDialog = ({ projectId, defaults, opened, onClose, onStart }: Readonly<{
  projectId: string;
  /** The settings a council starts with; undefined while they are not known. */
  defaults: CouncilSettings | undefined;
  opened: boolean;
  onClose: () => void;
  onStart: (participants: readonly ParticipantRequest[], settings: CouncilSettingsChange) => Promise<unknown>;
}>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  // Each seat keeps its own key while seats before it are taken away.
  const [seats, setSeats] = useState<readonly { key: number; seat: SeatDraft }[]>([{ key: 0, seat: EMPTY_SEAT }, { key: 1, seat: EMPTY_SEAT }]);
  const [nextKey, setNextKey] = useState(2);
  const [settings, setSettings] = useState<CouncilSettingsChange>({});
  const inForce = defaults === undefined ? undefined : { ...defaults, ...settings };
  const call = usePendingCall("council.start");
  const requests = seats.flatMap(({ seat }) => {
    const request = participantRequestOf(seat);
    return request === null ? [] : [request];
  });
  const isPicked = requests.length === seats.length;
  const groups = [...new Set(seats.flatMap(({ seat }) => seat.groups))];
  return (
    <Dialog opened={opened} onClose={onClose} title={t("council.start.title")} radius="lg" size="xl">
      <Stack gap="md" data-testid="start-council">
        <Text size="sm" c="dimmed">
          {t("council.start.hint")}
        </Text>
        {seats.map(({ key, seat }, index) => (
          <Fragment key={key}>
            {index > 0 && <Divider />}
            <Stack gap={4}>
              <Group justify="space-between" mih={28}>
                <Text fw={600} size="sm">
                  {t("council.start.seatTitle", { index: index + 1 })}
                </Text>
                {seats.length > 1 && (
                  <ActionIcon variant="subtle" color="gray" aria-label={t("council.start.removeSeat", { index: index + 1 })} onClick={() => { setSeats(seats.filter((current) => current.key !== key)); }}>
                    <IconTrash size={16} />
                  </ActionIcon>
                )}
              </Group>
              <SeatFields
                projectId={projectId}
                seat={seat}
                groups={groups}
                context={inForce?.context}
                isFirst={index === 0}
                name={t("council.start.seatName", { index: index + 1 })}
                onChange={(next) => { setSeats(seats.map((current) => (current.key === key ? { key, seat: next } : current))); }}
              />
            </Stack>
          </Fragment>
        ))}
        <Button variant="light" leftSection={<IconPlus size={16} />} onClick={() => { setSeats([...seats, { key: nextKey, seat: EMPTY_SEAT }]); setNextKey(nextKey + 1); }} style={{ alignSelf: "flex-start" }}>
          {t("council.start.addSeat")}
        </Button>
        {inForce !== undefined && (
          <>
            <Divider />
            <Fold label={t("council.settings.label")} says={<SettingsSummary settings={inForce} />}>
              <CouncilSettingsForm value={inForce} participants={[]} onChange={(change) => { setSettings({ ...settings, ...change }); }} />
            </Fold>
          </>
        )}
        <DialogFooter
          note={
            <>
              {!isPicked && (
                <Text size="xs" c="dimmed">
                  {t("council.start.pickEach")}
                </Text>
              )}
              <CouncilProblem error={call.error} />
            </>
          }
        >
          <Button fullWidth loading={call.pending} disabled={!isPicked} onClick={() => { void call.run(() => onStart(requests, settings)); }}>
            {t("council.start.go")}
          </Button>
        </DialogFooter>
      </Stack>
    </Dialog>
  );
};

/** One council of the plan: its page, when it was started, and choosing or deleting it, which waits while a round goes on in it. */
const CouncilRow = ({ projectId, planKey, council, deleting, isChosen, onChoose, onRemove }: Readonly<{
  projectId: string;
  planKey: string;
  council: CouncilSummary;
  /** How deleting this one stands. */
  deleting: ClickState;
  isChosen: boolean;
  onChoose: (on: boolean) => void;
  onRemove: () => void;
}>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const format = useFormat();
  return (
    <Stack gap={0}>
      <Group justify="space-between" wrap="nowrap">
        <Group gap="xs" wrap="nowrap" style={{ minWidth: 0 }}>
          <Checkbox size="xs" aria-label={t("council.delete.pick", { title: council.title })} disabled={council.busy} checked={isChosen} onChange={(event) => { onChoose(event.currentTarget.checked); }} />
          <Anchor component={Link} to={councilPagePath(projectId, planKey, council.id)} size="sm">
            <bdi>{council.title}</bdi>
          </Anchor>
        </Group>
        <Group gap="xs" wrap="nowrap">
          {council.busy && <Badge variant="light" color="blue">{t("council.busy")}</Badge>}
          <Text size="xs" c="dimmed">
            {format.dateTime(council.createdAt)}
          </Text>
          <ActionIcon variant="subtle" color="red" size="sm" aria-label={t("council.delete.one", { title: council.title })} disabled={council.busy} loading={deleting.busy !== null} onClick={onRemove}>
            <IconTrash size={14} />
          </ActionIcon>
        </Group>
      </Group>
      {council.busy && (
        <Text size="xs" c="dimmed" ta="end">
          {t("council.delete.stopFirst")}
        </Text>
      )}
      {deleting.error !== null && <StateView state={{ kind: "failed", message: deleting.error }} />}
    </Stack>
  );
};

/** A plan's councils, newest first, each opened on its own page, and starting another. */
export const CouncilsSection = ({ projectId, planKey }: Readonly<{ projectId: string; planKey: string }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const councils = useCouncils(projectId);
  const navigate = useNavigate();
  const [starting, setStarting] = useState(false);
  const start = useStartCouncil(projectId, planKey);
  const askedSeat = useSeatAsked("chat");
  const ours = (councils.data?.councils ?? []).filter((council) => council.planKey === planKey).sort((a, b) => b.createdAt.localeCompare(a.createdAt));
  const ids = ours.map((council) => council.id);

  useAction(
    () => ({
      descriptor: {
        key: "council.start",
        kind: ACTION_KINDS.write,
        on: { projectId, planKey },
        description: "Start a planning council on the open plan and open it: any number of participants, each on its own agent, connection and model, with any settings changed from the council's defaults.",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: { participants: { type: "array", items: PARTICIPANT_SCHEMA, minItems: 1 }, settings: SETTINGS_SCHEMA },
          required: ["participants"],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const seats = participantsArgument(args.participants).map((participant) => seatedAs(participant, askedSeat));
        const detail = await start(seats.map((seat) => seat.participant), args.settings === undefined ? {} : settingsArgument(args.settings, "settings"));
        return { ...detail, ...noted(seats.map((seat) => seat.note)) };
      },
    }),
    [projectId, planKey, askedSeat],
  );

  useAction(
    () => ({
      descriptor: {
        key: "council.open",
        kind: ACTION_KINDS.navigate,
        description: "Open one of the open plan's councils.",
        arguments: { type: "object", properties: { councilId: { type: "string", enum: enumOf(ids), description: "The council's id." } }, required: ["councilId"], additionalProperties: false },
      },
      isAvailable: () => ids.length > 0,
      run: (args) => { void navigate(councilPagePath(projectId, planKey, requiredTextArgument(args, "councilId"))); },
    }),
    [projectId, planKey, ids.join("|")],
  );

  const [chosen, setChosen] = useState<readonly string[]>([]);
  const [removing, setRemoving] = useState<readonly string[]>([]);
  const { click, of } = useClicksOn(`councils:${projectId}`);
  const queryClient = useQueryClient();
  const idle = new Set(ours.filter((council) => !council.busy).map((council) => council.id));
  const picked = chosen.filter((id) => idle.has(id));
  useAction(
    () => ({
      descriptor: {
        key: DELETE_KEY,
        kind: ACTION_KINDS.destructive,
        on: { projectId },
        description: "Delete councils of the open plan, one or several, with their participants' conversations. The plan and what was decided on it stay. One with a round going on is refused: stop the round first.",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: { councilIds: { type: "array", items: { type: "string", enum: enumOf(ids) }, minItems: 1, uniqueItems: true, description: "The councils' ids." } },
          required: ["councilIds"],
          additionalProperties: false,
        },
      },
      isAvailable: () => ids.length > 0,
      run: async (args) => {
        const wanted = textListArgument(args.councilIds, "councilIds");
        try {
          for (const id of wanted) await deleteCouncil(id);
        } finally {
          setChosen((now) => without(now, wanted));
          await queryClient.invalidateQueries({ queryKey: QUERY_KEYS.councils(projectId) });
        }
        return { deleted: wanted.length };
      },
    }),
    [projectId, ids.join("|"), queryClient],
  );
  const removed = ours.filter((council) => removing.includes(council.id));

  return (
    <Section title={t("council.label")}>
      <Stack gap="sm">
        <Group justify="space-between">
          <Text size="sm" c="dimmed">
            {t("council.intro")}
          </Text>
          <Group gap="xs">
            {picked.length > 0 && (
              <Button size="xs" variant="light" color="red" leftSection={<IconTrash size={14} />} onClick={() => { setRemoving(picked); }}>
                {t("council.delete.chosen", { number: picked.length })}
              </Button>
            )}
            <Button size="xs" leftSection={<IconPlus size={14} />} onClick={() => { setStarting(true); }}>
              {t("council.start.label")}
            </Button>
          </Group>
        </Group>
        <QueryState isPending={councils.isPending} error={councils.error} hasData={councils.data !== undefined} onRetry={() => void councils.refetch()} failureMessage={t("council.listFailed")}>
          {ours.length === 0 ? (
            <StateView state={{ kind: "empty", message: t("council.none") }} />
          ) : (
            <Stack gap={6} data-testid="council-list">
              {ours.map((council) => (
                <CouncilRow
                  key={council.id}
                  projectId={projectId}
                  planKey={planKey}
                  council={council}
                  deleting={of(council.id)}
                  isChosen={chosen.includes(council.id)}
                  onChoose={(on) => { setChosen((now) => toggled(now, council.id, on)); }}
                  onRemove={() => { setRemoving([council.id]); }}
                />
              ))}
            </Stack>
          )}
        </QueryState>
      </Stack>
      <ConfirmDialog
        opened={removed.length > 0}
        title={removed.length === 1 ? t("council.delete.title", { title: removed[0]?.title ?? "" }) : t("council.delete.titleMany", { number: removed.length })}
        body={t("council.delete.body")}
        action={t("council.delete.label")}
        onClose={() => { setRemoving([]); }}
        onConfirm={() => { for (const { id } of removed) void click(id, DELETE_KEY, { councilIds: [id] }); }}
      />
      {/* Kept while it is closed, so opening it again shows the seats as they were filled in. */}
      <StartCouncilDialog projectId={projectId} defaults={councils.data?.defaults} opened={starting} onClose={() => { setStarting(false); }} onStart={start} />
    </Section>
  );
};
