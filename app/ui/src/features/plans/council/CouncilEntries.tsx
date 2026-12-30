import { useOpenerFocus } from "@shared/hooks/use-return-focus";
import type { CouncilEntry, CouncilParticipant } from "@contracts/council";
import { COUNCIL_ACTIONS, COUNCIL_ENTRY_KINDS } from "@contracts/council";
import { NAMESPACES } from "@core/constants";
import { Badge, Button, Group, Paper, Spoiler, Stack, Text, Textarea } from "@mantine/core";
import { HostMark } from "@shared/agents/HostMark";
import { seatFrom } from "@shared/agents/seat-from";
import { useSeatName } from "@shared/agents/use-seat-name";
import { useFormat } from "@shared/format";
import { Blocks } from "@shared/markdown/Blocks";
import { parseBlocks } from "@shared/markdown/parse";
import surfaces from "@shared/ui/surfaces.module.css";
import { type ReactNode, useState } from "react";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import styles from "./council.module.css";
import { OpenConversation } from "./OpenConversation";
import { isParticipant, nameIn, roundsOf } from "./requests";
import { CouncilProblem } from "./CouncilProblem";
import { usePendingCall } from "@shared/hooks/use-pending-call";
import { useHeldWords } from "@shared/ui/held-words";

/** How much of an answer shows while it is folded, in pixels. */
const ANSWER_FOLD = 150;

/** The owner's answer to one question, written under what came of it. */
const DecideForm = ({ question, onDecide }: Readonly<{ question: number; onDecide: (question: number, text: string) => Promise<unknown> }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const [open, setOpen] = useState(false);
  const [text, setText] = useState("");
  const openButton = useOpenerFocus(open);
  useHeldWords(open && text.trim() !== "");
  const call = usePendingCall("council.decide");
  if (!open) {
    return (
      <Button ref={openButton} size="compact-xs" variant="light" onClick={() => { setOpen(true); }} style={{ alignSelf: "flex-start" }}>
        {t("council.decide.label")}
      </Button>
    );
  }
  return (
    <Stack gap={4}>
      <Textarea label={t("council.decide.text", { question })} description={t("council.decide.hint")} value={text} onChange={(event) => { setText(event.currentTarget.value); }} readOnly={call.pending} autosize minRows={2} dir="auto" autoFocus />
      <Group gap="xs">
        <Button
          size="xs"
          loading={call.pending}
          disabled={text.trim() === ""}
          onClick={() => {
            void call.run(() => onDecide(question, text.trim())).then((done) => {
              if (done) {
                setOpen(false);
                setText("");
              }
            });
          }}
        >
          {t("council.decide.go")}
        </Button>
        <Button size="xs" variant="subtle" onClick={() => { setOpen(false); }}>
          {t("council.decide.cancel")}
        </Button>
      </Group>
      <CouncilProblem error={call.error} />
    </Stack>
  );
};

/** Whether an answer changed the participant's earlier position or kept it; null for a first answer. */
const positionOf = (t: TFunction<typeof NAMESPACES.plans>, changed: boolean | null): string | null => {
  if (changed === null) return null;
  return changed ? t("council.entries.changed") : t("council.entries.kept");
};

const Said = ({ text }: Readonly<{ text: string }>) => <Blocks blocks={parseBlocks(text)} />;

/** An answer, folded to its start while it is long. */
const Folding = ({ text }: Readonly<{ text: string }>) => {
  const { t } = useTranslation();
  return (
    <Spoiler maxHeight={ANSWER_FOLD} showLabel={t("longText.more")} hideLabel={t("longText.less")} styles={{ control: { fontSize: "var(--mantine-font-size-sm)" } }}>
      <Said text={text} />
    </Spoiler>
  );
};

interface Shown {
  readonly projectId: string;
  readonly participants: readonly CouncilParticipant[];
}

/** One entry of the council, in the words of its kind; a refused edit, a missing answer and a budget reached are shown as such. */
const EntryCard = ({ projectId, entry, participants }: Readonly<Shown & { entry: CouncilEntry }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const format = useFormat();
  const seatName = useSeatName(projectId);
  const name = (id: string) => nameIn(participants, id);
  const by = (id: string) => (isParticipant(participants, id) ? name(id) : t("council.entries.owner"));
  const mark = (id: string) => {
    const host = participants.find((participant) => participant.id === id)?.seat.host;
    return host === undefined ? null : <HostMark host={host} size={16} />;
  };
  /** The agent and model behind a participant, which only the owner is shown. */
  const runsOn = (id: string) => {
    const seat = participants.find((participant) => participant.id === id)?.seat;
    return seat === undefined ? null : <Text size="xs" c="dimmed" style={{ overflowWrap: "anywhere" }}>{seatName(seatFrom(seat))}</Text>;
  };
  const card = (heading: ReactNode, body: ReactNode = null, tone: { color?: string; flag?: string } = {}) => (
    <Paper p="sm" radius="md" className={surfaces.solid} data-testid="council-entry" data-kind={entry.kind} {...(tone.flag === undefined ? {} : { "data-flag": tone.flag })}>
      <Stack gap={6}>
        <Group justify="space-between" gap="xs" align="flex-start" style={{ rowGap: 0 }}>
          <Text component="div" size="sm" fw={600} {...(tone.color === undefined ? {} : { c: tone.color })} style={{ overflowWrap: "anywhere" }}>
            {heading}
          </Text>
          <Text size="xs" c="dimmed" style={{ flex: "none" }}>
            {format.dateTime(entry.at)}
          </Text>
        </Group>
        {body}
      </Stack>
    </Paper>
  );
  switch (entry.kind) {
    case COUNCIL_ENTRY_KINDS.asked:
      return card(
        <>
          {t("council.entries.asked", { by: by(entry.by), question: entry.question, to: entry.to.length === 0 ? t("council.entries.everyone") : format.names(entry.to.map(name)) })}
          {entry.action !== COUNCIL_ACTIONS.ask && (
            <>
              {" "}
              <Badge size="xs" variant="light">{t(`council.actions.${entry.action}`)}</Badge>
            </>
          )}
        </>,
        <Said text={entry.text} />,
      );
    case COUNCIL_ENTRY_KINDS.answered: {
      const position = positionOf(t, entry.changed);
      return card(
        <Group gap={6} component="span">
          <Group gap={6} component="span" wrap="nowrap" align="flex-start">
            {mark(entry.participant)}
            <span>{t(entry.independent ? "council.entries.answeredAlone" : "council.entries.answered", { participant: name(entry.participant) })}</span>
          </Group>
          {position !== null && <Badge size="xs" variant="light" color={entry.changed === true ? "orange" : "gray"}>{position}</Badge>}
        </Group>,
        <>
          {runsOn(entry.participant)}
          <Folding text={entry.text} />
        </>,
      );
    }
    case COUNCIL_ENTRY_KINDS.unanswered: {
      const asked = participants.find((participant) => participant.id === entry.participant);
      return card(
        t("council.entries.unanswered", { participant: name(entry.participant) }),
        <Stack gap={6} align="flex-start">
          <Text size="sm">{entry.why ?? t("council.entries.unansweredHint")}</Text>
          {asked !== undefined && <OpenConversation projectId={projectId} participant={asked} />}
        </Stack>,
        { color: "orange", flag: "unanswered" },
      );
    }
    case COUNCIL_ENTRY_KINDS.edited:
      return entry.to === null
        ? card(t("council.entries.editRefused", { participant: name(entry.participant) }), <Text size="sm">{t("council.entries.editRefusedHint")}</Text>, { color: "red", flag: "stale" })
        : card(t("council.entries.edited", { participant: name(entry.participant) }));
    case COUNCIL_ENTRY_KINDS.verified:
      return card(t("council.entries.verified", { participant: name(entry.participant) }), <>{runsOn(entry.participant)}<Folding text={entry.text} /></>);
    case COUNCIL_ENTRY_KINDS.decided:
      return card(t("council.entries.decided", { by: by(entry.by), question: entry.question }), <Said text={entry.text} />, { color: "teal" });
    case COUNCIL_ENTRY_KINDS.stopped:
      return card(t("council.entries.stopped", { by: by(entry.by) }));
    case COUNCIL_ENTRY_KINDS.joined:
      return card(t("council.entries.joined", { participant: name(entry.participant) }));
    case COUNCIL_ENTRY_KINDS.left:
      return card(t("council.entries.left", { participant: name(entry.participant) }));
    case COUNCIL_ENTRY_KINDS.usage:
      return entry.budget
        ? card(t("council.entries.budget", { participant: name(entry.participant), tokens: format.number(entry.tokens) }), null, { color: "red", flag: "budget" })
        : card(t("council.entries.warning", { participant: name(entry.participant), tokens: format.number(entry.tokens) }), null, { color: "orange", flag: "warning" });
  }
};

/** Everything said and done in the council, by question: what came of each stands under it, with the owner's decision on it last. */
export const CouncilEntries = ({ entries, onDecide, ...shown }: Readonly<Shown & {
  entries: readonly CouncilEntry[];
  /** Records the owner's decision on a question; left out when the plan no longer waits, so none can go on its record. */
  onDecide?: (question: number, text: string) => Promise<unknown>;
}>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  if (entries.length === 0) return <Text size="sm" c="dimmed">{t("council.entries.none")}</Text>;
  return (
    <Stack gap="lg" data-testid="council-entries">
      {roundsOf(entries).map(({ asked, rest }, index) => (
        <Stack key={asked?.question ?? `before-${String(index)}`} gap="xs" data-testid="council-round">
          {asked !== null && <EntryCard entry={asked} {...shown} />}
          <Stack gap="xs" className={asked === null ? undefined : styles.replies}>
            {rest.map((entry, place) => (
              <EntryCard key={`${entry.kind}-${entry.at}-${String(place)}`} entry={entry} {...shown} />
            ))}
            {asked !== null && onDecide !== undefined && <DecideForm question={asked.question} onDecide={onDecide} />}
          </Stack>
        </Stack>
      ))}
    </Stack>
  );
};
