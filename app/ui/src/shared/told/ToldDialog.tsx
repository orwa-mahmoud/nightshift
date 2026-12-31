import { TOLD_KINDS, TOLD_STANDINGS, type ToldEntry, type ToldKind, type ToldResponse, type ToldStanding } from "@contracts/told";
import { NAMESPACES } from "@core/constants";
import { Anchor, Badge, Button, Group, Stack, Text, UnstyledButton } from "@mantine/core";
import { useHostName } from "@shared/agents/use-host-name";
import { useFormat } from "@shared/format";
import { MORE_PAGE_PATHS } from "@shared/more-pages";
import { RecordPart } from "@shared/records/RecordPart";
import { Dialog } from "@shared/ui/Dialog";
import { FindField, isFound } from "@shared/ui/FindField";
import { Folded } from "@shared/ui/Folded";
import { PathText } from "@shared/ui/PathText";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { ViewSwitch } from "@shared/ui/ViewSwitch";
import { IconBrain, IconChartTreemap, IconListDetails, IconListSearch } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { type ToldOf, useTold } from "./api";
import { ContextPicture } from "./ContextPicture";
import { FindingsDialog } from "./FindingsDialog";
import { ReviewDialog } from "./ReviewDialog";
import { type OpenedText, TextDialog } from "./TextDialog";
import { entryKey, takesRoom, tokensOf } from "./standing";
import classes from "./told.module.css";
import { useEntryName } from "./use-entry-name";

/** How each standing looks, in the order the entries of a group are listed: what the agent holds first. */
const STANDING_COLORS: Readonly<Record<ToldStanding, string>> = {
  [TOLD_STANDINGS.whole]: "teal",
  [TOLD_STANDINGS.start]: "yellow",
  [TOLD_STANDINGS.expected]: "blue",
  [TOLD_STANDINGS.named]: "gray",
  [TOLD_STANDINGS.later]: "gray",
  [TOLD_STANDINGS.unread]: "gray",
};
const ORDER = Object.keys(STANDING_COLORS);
/** How many entries of a group show before the rest is asked for. */
const ROWS = 6;

/** The two ways to look at the same parts: drawn to scale, or by name. */
const WAYS = { picture: "picture", list: "list" } as const;
type Way = (typeof WAYS)[keyof typeof WAYS];

const EntryRow = ({ entry, onOpen }: Readonly<{ entry: ToldEntry; onOpen: (entry: ToldEntry) => void }>) => {
  const { t } = useTranslation(NAMESPACES.told);
  const format = useFormat();
  const nameOf = useEntryName();
  return (
    <UnstyledButton className={classes.entry} onClick={() => { onOpen(entry); }} data-testid="told-entry" data-standing={entry.standing}>
      <Group justify="space-between" gap="xs" wrap="nowrap">
        <Text fw={600} size="sm" dir="auto" style={{ overflowWrap: "anywhere" }}>
          {nameOf(entry)}
        </Text>
        <Text size="xs" c="dimmed" style={{ whiteSpace: "nowrap", fontVariantNumeric: "tabular-nums" }}>
          {t(takesRoom(entry) ? "takes" : "wouldTake", { tokens: format.compact(entry.tokens) })}
        </Text>
      </Group>
      <Group gap={6}>
        <Badge size="xs" variant="light" tt="none" color={STANDING_COLORS[entry.standing]}>
          {t(`standings.${entry.standing}`)}
        </Badge>
        {entry.changed && (
          <Badge size="xs" variant="light" tt="none" color="orange">
            {t("changed")}
          </Badge>
        )}
        <Text size="xs" c="dimmed">
          {t(`owners.${entry.owner}`)}
        </Text>
      </Group>
      {entry.description !== "" && (
        <Text size="xs" lineClamp={2} dir="auto">
          {entry.description}
        </Text>
      )}
      {entry.path !== null && <PathText path={entry.path} size="xs" c="dimmed" />}
    </UnstyledButton>
  );
};

/** What the agent holds of all this, and whether its own record says so or the list is worked out. */
const Summary = ({ told, agent }: Readonly<{ told: ToldResponse; agent: string }>) => {
  const { t } = useTranslation(NAMESPACES.told);
  const format = useFormat();
  const held = tokensOf(told.entries.filter(takesRoom));
  return (
    <Stack gap={4}>
      <Text size="sm">{t(told.reported ? "holds" : "wouldHold", { agent, tokens: format.compact(held) })}</Text>
      <Text size="xs" c={told.reported ? "dimmed" : "orange"} role="note" data-testid="told-source">
        {t(told.reported ? "reported" : "workedOut", { agent })}
      </Text>
      {!told.known && (
        <Text size="xs" c="orange" role="note">
          {t("notKnown", { agent })}
        </Text>
      )}
    </Stack>
  );
};

/** The parts by name, under what each is, with a search; one kind alone where it was asked for. */
const ByName = ({ entries, only, onAll, onOpen }: Readonly<{ entries: readonly ToldEntry[]; only: ToldKind | null; onAll: () => void; onOpen: (entry: ToldEntry) => void }>) => {
  const { t } = useTranslation(NAMESPACES.told);
  const nameOf = useEntryName();
  const [sought, setSought] = useState("");
  const listed = entries.filter((entry) => only === null || entry.kind === only);
  const found = listed.filter((entry) => isFound(sought, [nameOf(entry), entry.description, entry.path ?? ""]));
  const groups = Object.values(TOLD_KINDS)
    .map((kind) => ({ kind, entries: found.filter((entry) => entry.kind === kind).sort((left, right) => ORDER.indexOf(left.standing) - ORDER.indexOf(right.standing)) }))
    .filter((group) => group.entries.length > 0);
  return (
    <Stack gap="md">
      <FindField label={t("find")} count={listed.length} value={sought} onChange={setSought} />
      {only !== null && (
        <Button size="compact-sm" variant="subtle" style={{ alignSelf: "flex-start" }} onClick={onAll}>
          {t("everyKind")}
        </Button>
      )}
      {groups.length === 0 && <Text size="sm" c="dimmed">{t("noneFound")}</Text>}
      {groups.map((group) => (
        <RecordPart key={group.kind} part={group.kind} title={t(`kinds.${group.kind}`)}>
          <Stack gap={4}>
            <Folded items={group.entries} rows={ROWS}>
              {(entry) => <EntryRow key={entryKey(entry)} entry={entry} onOpen={onOpen} />}
            </Folded>
          </Stack>
        </RecordPart>
      ))}
    </Stack>
  );
};

const ToldParts = ({ told, onOpen, onReview, onLeave }: Readonly<{ told: ToldResponse; onOpen: (entry: ToldEntry) => void; onReview: () => void; onLeave: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.told);
  const hostName = useHostName();
  const [way, setWay] = useState<Way>(WAYS.picture);
  const [only, setOnly] = useState<ToldKind | null>(null);
  if (told.host === null) return <StateView state={{ kind: "empty", icon: IconBrain, title: t("nobodyTitle"), message: t("nobody") }} />;
  return (
    <Stack gap="md">
      <Summary told={told} agent={hostName(told.host)} />
      <Group justify="space-between" gap="xs">
        <ViewSwitch
          label={t("ways.label")}
          value={way}
          options={[
            { value: WAYS.picture, label: t("ways.picture"), icon: <IconChartTreemap size={16} /> },
            { value: WAYS.list, label: t("ways.list"), icon: <IconListDetails size={16} /> },
          ]}
          onChange={(next) => { setOnly(null); setWay(next); }}
        />
        <Button size="xs" variant="light" leftSection={<IconListSearch size={16} />} onClick={onReview}>
          {t("review.open")}
        </Button>
      </Group>
      {way === WAYS.picture ? (
        <ContextPicture entries={told.entries} onOpen={onOpen} onKind={(kind) => { setOnly(kind); setWay(WAYS.list); }} />
      ) : (
        <ByName key={only ?? ""} entries={told.entries} only={only} onAll={() => { setOnly(null); }} onOpen={onOpen} />
      )}
      <Anchor component={Link} to={MORE_PAGE_PATHS.memories} size="sm" onClick={onLeave}>
        {t("allMemories")}
      </Anchor>
    </Stack>
  );
};

const ToldBody = ({ of, onLeave }: Readonly<{ of: ToldOf; onLeave: () => void }>) => {
  const told = useTold(of);
  const nameOf = useEntryName();
  const hostName = useHostName();
  const [text, setText] = useState<OpenedText | null>(null);
  const [asksReview, setAsksReview] = useState(false);
  const [reviewer, setReviewer] = useState<string | null>(null);
  return (
    <>
      <QueryState isPending={told.isPending} error={told.error} hasData={told.data !== undefined} onRetry={() => void told.refetch()}>
        {told.data !== undefined && (
          <ToldParts told={told.data} onLeave={onLeave} onReview={() => { setAsksReview(true); }} onOpen={(entry) => { setText({ name: nameOf(entry), path: entry.path, words: entry.text ?? entry.description, lock: entry.lock }); }} />
        )}
      </QueryState>
      <TextDialog text={text} onClose={() => { setText(null); }} />
      <ReviewDialog of={of} agent={hostName(told.data?.host ?? "")} opened={asksReview} onClose={() => { setAsksReview(false); }} onStarted={(sessionId) => { setAsksReview(false); setReviewer(sessionId); }} />
      <FindingsDialog sessionId={reviewer} onClose={() => { setReviewer(null); }} onLeave={onLeave} />
    </>
  );
};

/** Everything an agent was given besides the person's messages: whose each is, how much of it the agent has, and its text a press away. */
export const ToldDialog = ({ of, opened, onClose }: Readonly<{ of: ToldOf; opened: boolean; onClose: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.told);
  return (
    <Dialog opened={opened} onClose={onClose} title={t("title")} size="xl">
      <ToldBody of={of} onLeave={onClose} />
    </Dialog>
  );
};
