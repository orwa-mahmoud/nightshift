import { type AgentSession, type SessionAgent, type TakenOutSessions } from "@contracts/agent-sessions";
import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { toggled } from "@core/lists";
import { Alert, Button, Checkbox, Stack, Text, Tooltip } from "@mantine/core";
import { useAction } from "@shared/catalog/context";
import { useClick } from "@shared/catalog/use-click";
import { useFormat } from "@shared/format";
import { ConfirmDialog } from "@shared/ui/ConfirmButton";
import { Folded } from "@shared/ui/Folded";
import { ListRow } from "@shared/ui/listed";
import { PickedBar } from "@shared/ui/PickedBar";
import { StateView } from "@shared/ui/StateView";
import { IconTrash } from "@tabler/icons-react";
import { type ReactNode, useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { useTakeOut } from "./api";
import { PointerLinks } from "./SessionMarks";
import { sessionKey } from "./sessions";
import { useSessionWords } from "./words";

/** The catalog action that takes the sessions the person was asked about out of what their agents keep. */
const TAKE_OUT_KEY = "control-room.take-out-sessions";

type Sized = Pick<AgentSession, "agent" | "bytes">;

const roomOf = (sessions: readonly Sized[]): number => sessions.reduce((sum, { bytes }) => sum + (bytes ?? 0), 0);

/** The box that chooses one session. One that has to stay cannot be chosen, and its box says why. */
const PickBox = ({ session, chosen, onPick }: Readonly<{ session: AgentSession; chosen: boolean; onPick: (on: boolean) => void }>) => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const words = useSessionWords();
  const { stays } = session;
  const title = words.title(session);
  const why = stays === null ? "" : t(`storage.stays.${stays}`);
  return (
    <Tooltip label={why} disabled={stays === null} multiline maw={280}>
      <Checkbox
        size="sm"
        w="fit-content"
        aria-label={stays === null ? t("storage.out.pick", { title }) : `${title}: ${why}`}
        disabled={stays !== null}
        checked={chosen}
        onClick={(event) => { event.stopPropagation(); }}
        onChange={(event) => { onPick(event.currentTarget.checked); }}
      />
    </Tooltip>
  );
};

/** What the person has to know before the sessions go: the room, that none can be resumed, and what names them. */
const Before = ({ sessions, withoutTrash }: Readonly<{ sessions: readonly AgentSession[]; withoutTrash: number }>) => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const format = useFormat();
  const words = useSessionWords();
  const size = format.bytes(roomOf(sessions));
  const isForGood = withoutTrash === sessions.length;
  const named = sessions.filter(({ pointers }) => pointers.length > 0);
  return (
    <Stack gap="xs">
      <Text size="sm">{t(isForGood ? "storage.out.roomForGood" : "storage.out.room", { size })}</Text>
      <Text size="sm" fw={500}>{t(isForGood ? "storage.out.resumeForGood" : "storage.out.resume")}</Text>
      {withoutTrash > 0 && !isForGood && <Text size="sm" fw={500} c="red">{t("storage.out.someForGood", { count: withoutTrash, shown: format.number(withoutTrash) })}</Text>}
      {named.length > 0 && (
        <Stack gap="xs" data-testid="named-sessions">
          <Text size="sm">{t("storage.out.named")}</Text>
          <Folded items={named}>
            {(session) => (
              <ListRow key={sessionKey(session)} testId="named-session">
                <Text size="sm" fw={500} style={{ overflowWrap: "anywhere" }}><bdi>{words.title(session)}</bdi></Text>
                <PointerLinks pointers={session.pointers} />
              </ListRow>
            )}
          </Folded>
        </Stack>
      )}
      <Text size="xs" c="dimmed">{t("storage.out.lists")}</Text>
    </Stack>
  );
};

interface Came {
  readonly came: TakenOutSessions;
  /** What the person was asked about, which names a session that is gone by now. */
  readonly asked: readonly AgentSession[];
  /** The agents whose sessions the system has no Trash for. */
  readonly forGood: ReadonlySet<string>;
}

/** Brings what came of it into view: the button that began it stands below a list that may be long. */
const intoView = (shown: HTMLElement | null) => { shown?.scrollIntoView({ block: "center" }); };

/** What went and the room it took, and each session that stayed with the reason. */
const Result = ({ came: { moved, kept }, asked, forGood, onClose }: Readonly<Came & { onClose: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const format = useFormat();
  const titles = new Map(asked.map((session) => [sessionKey(session), session.title]));
  const ways = [
    { key: "storage.out.moved", went: moved.filter(({ agent }) => !forGood.has(agent)) },
    { key: "storage.out.deleted", went: moved.filter(({ agent }) => forGood.has(agent)) },
  ] as const;
  return (
    <Alert ref={intoView} color={kept.length === 0 ? "teal" : "yellow"} variant="light" withCloseButton onClose={onClose} data-testid="taken-out">
      <Stack gap="xs">
        {ways.map(({ key, went }) => went.length > 0 && <Text key={key} size="sm">{t(key, { count: went.length, shown: format.number(went.length), size: format.bytes(roomOf(went)) })}</Text>)}
        {kept.length > 0 && (
          <>
            <Text size="sm">{t("storage.out.kept", { count: kept.length, shown: format.number(kept.length) })}</Text>
            <Folded items={kept}>
              {(one) => (
                <ListRow key={sessionKey(one)} testId="kept-session" data-why={one.why}>
                  <Text size="sm" fw={500} style={{ overflowWrap: "anywhere" }}><bdi>{one.title ?? titles.get(sessionKey(one)) ?? t("storage.untitled")}</bdi></Text>
                  <Text size="sm">{t(`storage.stays.${one.why}`)}</Text>
                </ListRow>
              )}
            </Folded>
          </>
        )}
      </Stack>
    </Alert>
  );
};

interface TakingOut {
  /** The box that chooses a session, for its row and its card. */
  readonly pick: (session: AgentSession) => ReactNode;
  readonly choosing: { readonly all: readonly string[]; readonly chosen: readonly string[]; readonly onChange: (chosen: readonly string[]) => void };
  /** What came of it, above the list. */
  readonly result: ReactNode;
  /** What can be done with the chosen ones, and the question before it. */
  readonly bar: ReactNode;
}

/** Choosing sessions in the list and moving them to the Trash, asked about first, with what came of each. `first` are the ones chosen to begin with, by their keys. */
export const useTakingOut = (sessions: readonly AgentSession[], agents: readonly SessionAgent[], first?: readonly string[]): TakingOut => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const format = useFormat();
  const { mutateAsync: takeOut } = useTakeOut();
  const { click, busy, error } = useClick();
  const [chosen, setChosen] = useState<readonly string[]>([]);
  useEffect(() => { if (first !== undefined) setChosen(first); }, [first]);
  const [asked, setAsked] = useState<readonly AgentSession[]>([]);
  const [asking, setAsking] = useState(false);
  const [came, setCame] = useState<Came | null>(null);
  const free = useMemo(() => sessions.filter(({ stays }) => stays === null), [sessions]);
  const all = useMemo(() => free.map(sessionKey), [free]);
  const picked = useMemo(() => {
    const keys = new Set(chosen);
    return free.filter((session) => keys.has(sessionKey(session)));
  }, [free, chosen]);
  const forGood = useMemo(() => new Set(agents.filter(({ trash }) => !trash).map(({ agent }) => agent)), [agents]);
  const withoutTrash = asked.filter(({ agent }) => forGood.has(agent)).length;
  const isForGood = asked.length > 0 && withoutTrash === asked.length;
  useAction(
    () => ({
      descriptor: { key: TAKE_OUT_KEY, kind: ACTION_KINDS.destructive, description: "Move the sessions the person chose to the system's Trash, or delete them for good where it has none.", arguments: NO_ARGUMENTS },
      personOnly: true,
      run: async () => {
        const answer = await takeOut({ sessions: asked.map(({ agent, id }) => ({ agent, id })), forGood: withoutTrash > 0 });
        setCame({ came: answer, asked, forGood });
        setChosen([]);
        return answer;
      },
    }),
    [asked, forGood, withoutTrash, takeOut],
  );
  const pick = useCallback(
    (session: AgentSession) => <PickBox session={session} chosen={session.stays === null && chosen.includes(sessionKey(session))} onPick={(on) => { setChosen((now) => toggled(now, sessionKey(session), on)); }} />,
    [chosen],
  );
  return {
    pick,
    choosing: { all, chosen: picked.map(sessionKey), onChange: setChosen },
    result: (
      <div aria-live="polite">
        {error !== null && <StateView state={{ kind: "failed", message: error }} />}
        {came !== null && <Result {...came} onClose={() => { setCame(null); }} />}
      </div>
    ),
    bar: (
      <>
        {picked.length > 0 && (
          <PickedBar count={t("storage.out.chosen", { number: format.number(picked.length), size: format.bytes(roomOf(picked)) })} clear={t("storage.out.clear")} onClear={() => { setChosen([]); }}>
            <Button size="compact-sm" variant="light" color="red" leftSection={<IconTrash size={14} />} loading={busy !== null} onClick={() => { setAsked(picked); setAsking(true); }}>
              {t(picked.every(({ agent }) => forGood.has(agent)) ? "storage.out.delete" : "storage.out.move")}
            </Button>
          </PickedBar>
        )}
        <ConfirmDialog
          opened={asking}
          title={t(isForGood ? "storage.out.titleForGood" : "storage.out.title", { count: asked.length, shown: format.number(asked.length) })}
          body={<Before sessions={asked} withoutTrash={withoutTrash} />}
          action={t(isForGood ? "storage.out.delete" : "storage.out.move")}
          onClose={() => { setAsking(false); }}
          onConfirm={() => { setCame(null); void click(TAKE_OUT_KEY, {}); }}
        />
      </>
    ),
  };
};
