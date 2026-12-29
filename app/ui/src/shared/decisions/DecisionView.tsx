import { useOpenerFocus } from "@shared/hooks/use-return-focus";
import { NAMESPACES } from "@core/constants";
import { Anchor, Badge, Button, Group, Paper, SimpleGrid, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { Blocks } from "@shared/markdown/Blocks";
import { InlineRuns, InlineText } from "@shared/markdown/InlineText";
import type { Block, Inline } from "@shared/markdown/parse";
import { parseBlocks, parseInline, plainText, plainWords } from "@shared/markdown/parse";
import { recordLinks } from "@shared/records/paths";
import { Fact, RecordPart } from "@shared/records/RecordPart";
import type { RecordEntry, ReaderSurface } from "@shared/records/RecordReader";
import { READER_SURFACES, RecordReader } from "@shared/records/RecordReader";
import { useWho } from "@shared/who";
import { IconPencil } from "@tabler/icons-react";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { DECISION_STATES } from "@contracts/plans";
import classes from "./decision-view.module.css";
import { type Answer, type AnswerFields, AnswerForm, type AnswerFormState, beganKey, decisionKey, isListed, itemWords, type ProjectDecision, startFields, STATE_COLOURS } from "./answer";
import { DecidedBy } from "./DecidedBy";
import { InOldList } from "./InOldList";
import { conversationIn, OpenConversation, withoutConversation } from "./OpenConversation";
import { wentTo } from "./went-to";
import { useHeldWords } from "../ui/held-words";

/** A line a decision writes as `**Label:** text`: how to undo it, or any other choice it names. */
const OPTION = /^\*\*([^*:\n]+):\*\*(.*)$/;

const ANSWER_HEADING = "\n## Answer\n";

/** A record's parts: what was asked, and each answer under it, the first given first. */
const partsOf = (text: string): readonly string[] => `\n${text.replaceAll("\r\n", "\n")}`.split(ANSWER_HEADING);

/** What was asked, without the answers under it and the line that names its conversation. */
const askedIn = (text: string): string => withoutConversation((partsOf(text)[0] ?? "").slice(1));

/** The answers a later one took the place of, the latest first. */
const earlierAnswersIn = (text: string): readonly string[] => partsOf(text).slice(1, -1).map((said) => said.trim()).reverse();

/** What an answered decision holds: its answer, a way to change it, and the answers before it. */
const Answered = ({ decision, onAnswered, form }: Readonly<{ decision: ProjectDecision; onAnswered: () => void; form: AnswerFormState | undefined }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const format = useFormat();
  const who = useWho();
  const [changing, setChanging] = useState(false);
  const changeButton = useOpenerFocus(changing);
  const links = useMemo(() => recordLinks(decision.projectId, decision.path), [decision.projectId, decision.path]);
  const earlier = useMemo(() => earlierAnswersIn(decision.text), [decision.text]);
  const went = wentTo(decision);
  return (
    <Stack gap="sm">
      <SimpleGrid cols={{ base: 1, sm: 2 }} spacing="sm">
        <Fact label={t("columns.status")}>{t(`state.${decision.state}`)}</Fact>
        {decision.by !== "" && <Fact label={t("card.by")}>{who(decision)}</Fact>}
        <Fact label={t("card.answered")}>{decision.answeredAt === "" ? t("card.answeredUnknown") : format.dateTime(decision.answeredAt)}</Fact>
        {decision.answer !== "" && <Fact label={t("card.said")}>{decision.answer}</Fact>}
        {went !== null && (
          <Fact label={t(`card.went.${went.kind}`)}>
            <Anchor component={Link} to={went.link} size="sm">
              <bdi>{went.title}</bdi>
            </Anchor>
          </Fact>
        )}
      </SimpleGrid>
      {!decision.notice && !isListed(decision) && !changing && (
        <Button ref={changeButton} variant="default" size="xs" style={{ alignSelf: "flex-start" }} leftSection={<IconPencil size={14} />} onClick={() => { setChanging(true); }}>
          {t("change.label")}
        </Button>
      )}
      {changing && (
        <Stack gap="sm" data-testid="decision-change">
          <Text size="sm">{went === null ? t("change.about") : t(`change.stays.${went.kind}`, { title: went.title })}</Text>
          <AnswerForm decision={decision} change form={form} onAnswered={() => { setChanging(false); onAnswered(); }} />
          <Button variant="subtle" color="gray" size="xs" style={{ alignSelf: "flex-start" }} onClick={() => { setChanging(false); }}>
            {t("change.cancel")}
          </Button>
        </Stack>
      )}
      {earlier.length > 0 && (
        <Stack gap="xs" data-testid="earlier-answers">
          <Text size="xs" c="dimmed">{t("change.earlier")}</Text>
          {earlier.map((said, index) => (
            <Paper key={`${String(earlier.length - index)}-${said}`} withBorder radius="md" p="sm">
              <Blocks blocks={parseBlocks(said)} context={links} />
            </Paper>
          ))}
        </Stack>
      )}
    </Stack>
  );
};

/** A decision's text taken apart: the question, the default it applies, and each other option it names. */
interface DecisionParts {
  readonly question: readonly Block[];
  readonly applied: readonly Inline[] | null;
  readonly options: readonly { readonly label: string; readonly text: readonly Inline[] }[];
}

/** The default a question ships with, as its record writes it: a `**Default:**` line of its own, or `· Default:` after the question. */
const DEFAULT_APPLIED = /(?:^|\n|·)[ \t]*(?:\*\*)?default(?: applied)?(?:\*\*)?:(?:\*\*)?[ \t]*(\S[^\n]*)/i;

const SEPARATOR = "·";

/** A `Label:` or `**Label:**` at the start of a text. */
const LABEL = /^(?:\*\*)?[^*\n:]+(?:\*\*)?:/;

/** Where the next ` · Label:` on the line begins, which ends the default and stays with the question; -1 when there is none. */
const nextLabelIn = (line: string): number => {
  let at = line.indexOf(SEPARATOR);
  while (at !== -1) {
    const after = line.slice(at + SEPARATOR.length);
    const label = after.trimStart();
    if (at !== line.slice(0, at).trimEnd().length && label !== after && LABEL.test(label)) return at;
    at = line.indexOf(SEPARATOR, at + SEPARATOR.length);
  }
  return -1;
};

/** Where a default sits in what was asked: its words, and the question with that clause and its separator taken out. */
interface AppliedDefault {
  readonly words: string;
  readonly question: string;
}

/** The default in what was asked, and the question without it; null when the record names none. */
const appliedIn = (asked: string): AppliedDefault | null => {
  const match = DEFAULT_APPLIED.exec(asked);
  const captured = match?.[1];
  if (match === null || captured === undefined) return null;
  const next = nextLabelIn(captured);
  const words = (next === -1 ? captured : captured.slice(0, next)).trim();
  if (words === "") return null;
  const end = match.index + match[0].length;
  let from = match.index;
  // The `·` that introduces the default, and the spaces before it, leave with the default.
  if (asked[from] === SEPARATOR) {
    while (from > 0 && (asked[from - 1] === " " || asked[from - 1] === "\t")) from -= 1;
  }
  const rest = next === -1 ? "" : ` ${captured.slice(next)}`;
  const lines = `${asked.slice(0, from)}${rest}${asked.slice(end)}`.split("\n").map((line) => line.trimEnd());
  const question = lines.join("\n").replace(/\n{3,}/g, "\n\n").trim();
  return { words, question };
};

const decisionParts = (text: string): DecisionParts => {
  const found = appliedIn(text);
  const asked = found === null ? text : found.question;
  const question: string[] = [];
  const options: { label: string; text: readonly Inline[] }[] = [];
  for (const line of asked.split("\n")) {
    const option = OPTION.exec(line.trim());
    if (option === null) question.push(line);
    else options.push({ label: (option[1] ?? "").trim(), text: parseInline((option[2] ?? "").trimStart()) });
  }
  return { question: parseBlocks(question.join("\n")), applied: found === null ? null : parseInline(found.words), options };
};

/** The default a decision applies until it is answered; null when its record names none. */
export const defaultOf = (text: string): readonly Inline[] | null => {
  const found = appliedIn(askedIn(text));
  return found === null ? null : parseInline(found.words);
};

/** The start of what was asked, in one run of plain words; empty when the record holds only its title. */
export const askedStart = (text: string): string => parseBlocks(askedIn(text)).flatMap((block) => (block.kind === "paragraph" ? [plainText(block.inline)] : [])).join(" ");

/**
 * One decision as a card: where it was parked and when, its question, the default it applies, each
 * other option it names, and its answer. Its title is the question, so it leads the card; the reader's
 * heading stays short. An open one carries the controls that answer it, or without a file of its own,
 * the way to one.
 */
export const DecisionView = ({ decision, onAnswered, form, onOpenItem }: Readonly<{ decision: ProjectDecision; onAnswered: () => void; form?: AnswerFormState | undefined; /** Opens the item it came up in, where the page can. */ onOpenItem?: (() => void) | undefined }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const format = useFormat();
  const parts = useMemo(() => decisionParts(askedIn(decision.text)), [decision.text]);
  const links = useMemo(() => recordLinks(decision.projectId, decision.path), [decision.projectId, decision.path]);
  const open = decision.state === DECISION_STATES.open && !decision.notice;
  const conversation = conversationIn(decision.text);
  const answering = isListed(decision) ? (
    <InOldList decision={decision} />
  ) : (
    <AnswerForm key={decisionKey(decision)} decision={decision} onAnswered={onAnswered} form={form} />
  );
  return (
    <Stack gap="md" data-testid="decision-view">
      <section className={classes.ask} data-part="question" aria-label={t("card.question")}>
        <Text className={classes.askTitle}>
          <InlineText text={decision.title} />
        </Text>
        {parts.question.length > 0 && (
          <div data-testid="decision-text" className={classes.question}>
            <Blocks blocks={parts.question} context={links} />
          </div>
        )}
        {parts.applied !== null && (
          <div className={classes.applied} data-testid="decision-applied" data-part="default">
            <Text className={classes.appliedLabel}>{t("card.default")}</Text>
            <div className={classes.appliedText}>
              <InlineRuns inline={parts.applied} context={links} />
            </div>
          </div>
        )}
      </section>
      <Group component="header" data-part="header" gap="xs" wrap="wrap" align="center">
        <Badge variant="light" color={STATE_COLOURS[decision.state]} style={{ flex: "none" }} data-testid="decision-status">
          {t(`state.${decision.state}`)}
        </Badge>
        <Text size="xs" c="dimmed" style={{ flex: 1, minWidth: 0, overflowWrap: "anywhere" }}>
          {[decision.projectName, decision.shift, itemWords(decision), decision.created === "" ? "" : t(beganKey(decision), { when: format.dateTime(decision.created) })].filter((part) => part !== "").join(" · ")}
        </Text>
        {onOpenItem !== undefined && (
          <Button variant="subtle" size="compact-sm" style={{ flex: "none" }} onClick={onOpenItem}>
            {t("card.openItem")}
          </Button>
        )}
      </Group>
      <DecidedBy decision={decision} />
      {conversation !== null && <OpenConversation projectId={decision.projectId} label={conversation} />}
      {parts.options.length > 0 && (
        <RecordPart title={t(decision.made === true ? "card.reasons" : "card.options")} part="options">
          <SimpleGrid cols={{ base: 1, sm: parts.options.length > 1 ? 2 : 1 }} spacing="sm">
            {parts.options.map((option) => (
              <Paper key={option.label} withBorder radius="md" p="sm" data-testid="decision-option">
                <Fact label={option.label}>
                  <InlineRuns inline={option.text} context={links} />
                </Fact>
              </Paper>
            ))}
          </SimpleGrid>
        </RecordPart>
      )}
      <RecordPart title={t("card.answer")} part="answer">
        {open ? answering : <Answered key={decisionKey(decision)} decision={decision} onAnswered={onAnswered} form={form} />}
      </RecordPart>
    </Stack>
  );
};

/** A decision's title as a person reads it: its Markdown marks taken out. */
export const decisionTitle = (decision: ProjectDecision): string => plainWords(decision.title);

/** The item a decision belongs to, as its short name: the part of its item line before the dash that starts the title. */
const itemNameOf = (line: string): string | undefined => {
  const dash = line.search(/\s—\s/);
  const name = dash < 0 ? "" : line.slice(0, dash).trimEnd();
  return name === "" ? undefined : name;
};

/** The reader's short heading for a decision: which item it is about, when it names one. */
const useDecisionHeading = () => {
  const { t } = useTranslation(NAMESPACES.decisions);
  return useCallback(
    (decision: ProjectDecision): string => {
      const item = itemNameOf(decision.item);
      return item === undefined ? t("reader.heading") : t("reader.headingOn", { item });
    },
    [t],
  );
};

/**
 * One decision as an entry of the reader. In full view, answering it goes on to `next`; otherwise it
 * closes the reader. `form` is what its answer holds so far.
 */
const decisionEntry = (decision: ProjectDecision, next: ProjectDecision | undefined, onAnswered: (decision: ProjectDecision, next: string | null) => void, form: AnswerFormState, heading: string, onOpenItem: (() => void) | undefined): RecordEntry => ({
  key: decisionKey(decision),
  title: decisionTitle(decision),
  heading,
  filePath: decision.path,
  render: ({ full }) => <DecisionView decision={decision} form={form} onOpenItem={onOpenItem} onAnswered={() => { onAnswered(decision, full && next !== undefined ? decisionKey(next) : null); }} />,
});

/** What was filled in for a decision and not sent, with the answer its form had opened on. */
interface Unsent {
  readonly fields: AnswerFields;
  readonly openedOn: Answer | undefined;
}

/**
 * The answers being given in one reader: what is typed for a decision stays while the page does, so closing the reader or
 * moving to another decision loses none of it. `startAnswer` is the answer the decision `openKey` was opened on.
 */
const useUnsentAnswers = (openKey: string | null, startAnswer: Answer | undefined) => {
  const [unsent, setUnsent] = useState<Readonly<Record<string, Unsent>>>({});
  // Closing it ends what a form was opened on, so the same button opens it on its answer again.
  useEffect(() => {
    if (openKey === null) setUnsent((all) => Object.fromEntries(Object.entries(all).map(([key, { fields }]) => [key, { fields, openedOn: undefined }])));
  }, [openKey]);
  const formOf = useCallback(
    (decision: ProjectDecision): AnswerFormState => {
      const key = decisionKey(decision);
      const openedOn = key === openKey ? startAnswer : undefined;
      const { fields, openedOn: before } = unsent[key] ?? { fields: startFields(decision), openedOn: undefined };
      return {
        // Opened again on another answer, it takes that one and keeps the words.
        fields: openedOn === undefined || openedOn === before ? fields : { ...fields, answer: openedOn },
        onChange: (next) => { setUnsent((all) => ({ ...all, [key]: { fields: next, openedOn } })); },
      };
    },
    [unsent, openKey, startAnswer],
  );
  const sent = useCallback((key: string) => { setUnsent((all) => Object.fromEntries(Object.entries(all).filter(([of]) => of !== key))); }, []);
  const isUnsent = (decision: ProjectDecision): boolean => (unsent[decisionKey(decision)]?.fields.note ?? "").trim() !== "";
  return { formOf, sent, isUnsent };
};

/** Whether a decision still waits for an answer. */
const waits = (decision: ProjectDecision): boolean => decision.state === DECISION_STATES.open;

/**
 * The decisions of a list, one open at a time: a dialog over the page, or filling the screen.
 * In full view an answered decision gives way to the next one that waits, so a run of them is answered
 * without leaving it. `startAnswer` is the answer the opened decision's form starts on.
 */
export const DecisionReader = ({
  decisions,
  openKey,
  onOpen,
  surface = READER_SURFACES.dialog,
  startAnswer,
  focusInstead,
  itemOf,
}: Readonly<{ decisions: readonly ProjectDecision[]; openKey: string | null; onOpen: (key: string | null) => void; surface?: ReaderSurface; startAnswer?: Answer | undefined; focusInstead?: (() => HTMLElement | null) | undefined; /** The way to the item a decision came up in; undefined for one that names none the page has. */ itemOf?: ((decision: ProjectDecision) => (() => void) | undefined) | undefined }>) => {
  const found = decisions.find((decision) => decisionKey(decision) === openKey);
  // An answer can take the open decision out of the list before its form hears back; the reader
  // keeps it until it closes, so the person's own answer never reads as the record going away.
  const held = useRef<ProjectDecision | undefined>(undefined);
  if (found !== undefined) held.current = found;
  else if (held.current !== undefined && decisionKey(held.current) !== openKey) held.current = undefined;
  const opened = found ?? held.current;
  const shown = found === undefined && opened !== undefined ? [...decisions, opened] : decisions;
  const headingOf = useDecisionHeading();
  const { formOf, sent, isUnsent } = useUnsentAnswers(openKey, startAnswer);
  // One answered elsewhere meanwhile has no use for the words any more, unless it is on screen.
  useHeldWords(shown.some((decision) => isUnsent(decision) && (waits(decision) || decisionKey(decision) === openKey)));
  const openNow = useRef(openKey);
  useLayoutEffect(() => { openNow.current = openKey; });
  const answered = useCallback((decision: ProjectDecision, next: string | null) => {
    sent(decisionKey(decision));
    // An answer saved after the person moved on leaves what is open now as it is.
    if (openNow.current === decisionKey(decision)) onOpen(next);
  }, [onOpen, sent]);
  const entries = useMemo<readonly RecordEntry[]>(() => shown.map((decision, index) => decisionEntry(decision, shown.slice(index + 1).find(waits) ?? shown.slice(0, index).findLast(waits), answered, formOf(decision), headingOf(decision), itemOf?.(decision))), [shown, answered, formOf, headingOf, itemOf]);
  return <RecordReader projectId={opened?.projectId ?? ""} entries={entries} openKey={openKey} onOpen={onOpen} surface={surface} focusInstead={focusInstead} />;
};
