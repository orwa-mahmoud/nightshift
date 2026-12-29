import type { CommentKind, ItemReview, ReceiptComment, ReviewAction, ReviewResponse, RevisionPlace } from "@contracts/shifts";
import { COMMENT_KINDS, REVIEW_STANDINGS, REVISION_PLACES, SHIFT_PATHS } from "@contracts/shifts";
import { SHIPPED_COMMENT_KIND } from "@contracts/settings";
import { cutText } from "@core/cut-text";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Badge, Button, Code, Group, NumberInput, Paper, Select, Stack, Text, Textarea } from "@mantine/core";
import { sendJson } from "@shared/api/client";
import { useFailureText } from "@shared/api/failure";
import { fillPath } from "@shared/api/paths";
import { PERSON_CLICK } from "@shared/delegation/api";
import { useFormat } from "@shared/format";
import { PlanPicker } from "@shared/plans/PlanPicker";
import { useSettings } from "@shared/settings/use-settings";
import { withKeys } from "@shared/ui/keys";
import { useWho } from "@shared/who";
import { IconMessagePlus } from "@tabler/icons-react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { type MouseEvent, type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { RecordPart } from "./RecordPart";
import { useHeldWords } from "../ui/held-words";

/** The longest piece of a line a comment quotes as what it is about. */
const QUOTED_MAX = 120;

const STANDING_COLOURS = { [REVIEW_STANDINGS.waiting]: "gray", [REVIEW_STANDINGS.reviewed]: "teal", [REVIEW_STANDINGS.sentBack]: "orange" } as const;
const KIND_COLOURS = { [COMMENT_KINDS.note]: "gray", [COMMENT_KINDS.question]: "blue", [COMMENT_KINDS.request]: "grape" } as const;

interface ReviewTarget {
  readonly projectId: string;
  readonly shiftId: string;
  readonly receiptId: string;
}

/** Sends one review action for a receipt's item, and has the shift read again so every count follows. */
const useReviewAction = ({ projectId, shiftId, receiptId }: ReviewTarget) => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (action: ReviewAction) => sendJson<ReviewResponse>(fillPath(SHIFT_PATHS.receiptReview, { projectId, shiftId, receiptId }), "POST", action, undefined, PERSON_CLICK),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: QUERY_KEYS.shift(projectId, shiftId) }),
  });
};

const Failure = ({ error }: Readonly<{ error: unknown }>) => {
  const words = useFailureText();
  if (error === null) return null;
  return (
    <Text size="xs" c="red" role="alert">
      {words(error)}
    </Text>
  );
};

/** Keeps Escape in a field that holds something from closing the receipt around it, and losing what was written. */
const keepsOnEscape = (text: string) => ({ "data-mantine-stop-propagation": text.trim() !== "" });

/** Where a comment stands: a note is kept; a question or request is open until the agent answers it, then resolved. */
const commentState = (comment: ReceiptComment): "kept" | "open" | "resolved" => {
  if (comment.kind === COMMENT_KINDS.note) return "kept";
  return comment.open ? "open" : "resolved";
};

/** One comment with what the agent answered under it. */
const Comment = ({ comment }: Readonly<{ comment: ReceiptComment }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const who = useWho();
  const state = commentState(comment);
  return (
    <Paper withBorder radius="md" p="xs" data-testid="receipt-comment" data-kind={comment.kind} data-state={state}>
      <Stack gap={4}>
        <Group gap="xs" wrap="nowrap">
          <Badge size="xs" variant="light" color={KIND_COLOURS[comment.kind]}>
            {t(`itemReview.kinds.${comment.kind}`)}
          </Badge>
          <Text size="xs" c="dimmed" style={{ flex: 1, minWidth: 0 }} truncate>
            {who(comment)} · {format.span(comment.at)}
          </Text>
          {comment.kind !== COMMENT_KINDS.note && (
            <Badge size="xs" variant="outline" color={comment.open ? "orange" : "teal"}>
              {t(`itemReview.states.${state}`)}
            </Badge>
          )}
        </Group>
        <Text size="sm" dir="auto" style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>
          {comment.text}
        </Text>
        {withKeys(comment.replies, (reply) => `${reply.at} ${reply.text}`).map(({ key, item: reply }) => (
          <Stack key={key} gap={2} ps="sm" style={{ borderInlineStart: "2px solid var(--mantine-color-default-border)" }} data-testid="comment-reply">
            <Text size="xs" c="dimmed">
              {t("itemReview.reply")} · {format.span(reply.at)}
              {reply.commit !== "" && (
                <>
                  {" · "}
                  {t("itemReview.resolvedBy")} <Code dir="ltr">{reply.commit}</Code>
                </>
              )}
            </Text>
            <Text size="sm" dir="auto" style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>
              {reply.text}
            </Text>
          </Stack>
        ))}
      </Stack>
    </Paper>
  );
};

/** Whether a comment is about the section under `heading`: it names the section, alone or before the line it quotes. */
const isOn = (comment: ReceiptComment, heading: string): boolean => comment.on === heading || comment.on.startsWith(`${heading} — `);

/** The comments on the section under `heading`. */
export const commentsOn = (review: ItemReview | null, heading: string): readonly ReceiptComment[] => (review?.comments ?? []).filter((comment) => isOn(comment, heading));

/** The words selected inside `part`; empty when the selection is anywhere else on the page, or reaches out of it. */
const selectedIn = (part: Element | null): string => {
  const selection = window.getSelection();
  if (selection === null || part === null) return "";
  return part.contains(selection.anchorNode) && part.contains(selection.focusNode) ? selection.toString() : "";
};

/** A comment being written on `on`: a section, or a line of it. */
const CommentForm = ({ target, on, onClose }: Readonly<{ target: ReviewTarget; on: string; onClose: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const settings = useSettings();
  const send = useReviewAction(target);
  const [text, setText] = useState("");
  useHeldWords(text.trim() !== "");
  const [picked, setPicked] = useState<CommentKind | null>(null);
  const kind = picked ?? settings.data?.settings.commentKind ?? SHIPPED_COMMENT_KIND;
  return (
    <Paper withBorder radius="md" p="xs" data-testid="comment-form">
      <Stack gap="xs">
        <Text size="xs" c="dimmed" style={{ overflowWrap: "anywhere" }}>
          {t("itemReview.about", { on })}
        </Text>
        <Select
          size="xs"
          label={t("itemReview.kind")}
          value={kind}
          onChange={(value) => { setPicked(Object.values(COMMENT_KINDS).find((each) => each === value) ?? null); }}
          data={Object.values(COMMENT_KINDS).map((each) => ({ value: each, label: t(`itemReview.kindChoices.${each}`) }))}
          allowDeselect={false}
        />
        <Textarea aria-label={t("itemReview.text")} placeholder={t("itemReview.text")} value={text} onChange={(event) => { setText(event.currentTarget.value); }} readOnly={send.isPending} autosize minRows={2} maxRows={8} autoFocus dir="auto" {...keepsOnEscape(text)} />
        <Group gap="xs" justify="flex-end">
          <Button size="compact-xs" variant="default" onClick={onClose}>
            {t("itemReview.cancel")}
          </Button>
          <Button size="compact-xs" loading={send.isPending} disabled={text.trim() === ""} onClick={() => { send.mutate({ action: "comment", kind, on, text: text.trim() }, { onSuccess: onClose }); }}>
            {t("itemReview.send")}
          </Button>
        </Group>
        <Failure error={send.error} />
      </Stack>
    </Paper>
  );
};

/**
 * A section of a receipt as a card, with the comments on it and the way to add one: a note, a
 * question or a request, about the section, or about the line selected in it when one is.
 */
export const CommentedPart = ({ target, title, part, review, canWrite, warns = false, children }: Readonly<{ target: ReviewTarget; title: string; part: string; review: ItemReview | null; canWrite: boolean; warns?: boolean; children: ReactNode }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const [on, setOn] = useState<string | null>(null);
  const begin = (event: MouseEvent<HTMLButtonElement>) => {
    // A line selected in the section is what the comment is about; with none, the section is.
    const picked = cutText(selectedIn(event.currentTarget.closest("[data-part]")).replace(/\s+/g, " ").trim(), QUOTED_MAX);
    setOn(picked === "" ? title : `${title} — ${picked}`);
  };
  const write = canWrite && on === null && (
    <Button size="compact-xs" variant="subtle" color="gray" style={{ flex: "none" }} leftSection={<IconMessagePlus size={14} />} onClick={begin} aria-label={t("itemReview.commentOn", { section: title })}>
      {t("itemReview.comment")}
    </Button>
  );
  return (
    <RecordPart title={title} part={part} warns={warns} aside={write}>
      {children}
      {commentsOn(review, title).map((comment) => (
        <Comment key={comment.id} comment={comment} />
      ))}
      {on !== null && <CommentForm target={target} on={on} onClose={() => { setOn(null); }} />}
    </RecordPart>
  );
};

/** A revision as it is being written: why, and where it goes. */
interface Revision {
  readonly reason: string;
  readonly place: RevisionPlace;
  /** The plan's name; empty until one is picked or named. */
  readonly plan: string;
  readonly position: number | string;
}

const NO_REVISION: Revision = { reason: "", place: REVISION_PLACES.next, plan: "", position: "" };

/** A plan's name in the place a verdict names. */
const PLAN_NAMED = /^plan (.+)$/u;
/** The places a verdict names besides a plan, in the words the review record keeps them in. */
const PLACES_NAMED: Readonly<Record<string, typeof REVISION_PLACES.next | typeof REVISION_PLACES.now>> = { "the next shift": REVISION_PLACES.next, "the running shift": REVISION_PLACES.now };

/** Where a revision went, from the words its verdict keeps. */
const useWentTo = () => {
  const { t } = useTranslation(NAMESPACES.shifts);
  return (to: string): string => {
    const place = PLACES_NAMED[to];
    if (place !== undefined) return t(`itemReview.went.${place}`);
    const plan = PLAN_NAMED.exec(to)?.[1];
    return plan === undefined ? to : t("itemReview.went.plan", { plan });
  };
};

/** Why an item goes back and where its revision goes. What is written stays with `onChange`'s owner, so closing the form loses none of it. */
const SendBackForm = ({ target, running, said, onChange, onClose, onSent }: Readonly<{ target: ReviewTarget; /** Whether the shift runs, so a revision can still join it. */ running: boolean; said: Revision; onChange: (said: Revision) => void; onClose: () => void; onSent: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const send = useReviewAction(target);
  const { reason, plan, position } = said;
  useHeldWords(reason.trim() !== "");
  const places = Object.values(REVISION_PLACES).filter((place) => running || place !== REVISION_PLACES.now);
  // The shift may have ended since it was chosen.
  const place = places.includes(said.place) ? said.place : REVISION_PLACES.next;
  const intoPlan = place === REVISION_PLACES.plan;
  const lacks = (): "reason" | "plan" | null => {
    if (reason.trim() === "") return "reason";
    return intoPlan && plan.trim() === "" ? "plan" : null;
  };
  const lacking = lacks();
  const sendBack = () => {
    send.mutate(
      {
        action: "send-back",
        reason: reason.trim(),
        to: place,
        ...(intoPlan ? { plan: plan.trim() } : {}),
        ...(intoPlan && typeof position === "number" && position >= 1 ? { place: position } : {}),
      },
      { onSuccess: onSent },
    );
  };
  return (
    <Stack gap="xs" data-testid="send-back-form">
      <Textarea
        label={t("itemReview.reason")}
        description={t("itemReview.reasonHint")}
        value={reason}
        onChange={(event) => { onChange({ ...said, reason: event.currentTarget.value }); }}
        readOnly={send.isPending}
        autosize
        minRows={2}
        maxRows={8}
        required
        autoFocus
        dir="auto"
        {...keepsOnEscape(reason)}
      />
      <Select
        size="xs"
        label={t("itemReview.where")}
        value={place}
        onChange={(value) => { onChange({ ...said, place: places.find((candidate) => candidate === value) ?? REVISION_PLACES.next }); }}
        data={places.map((value) => ({ value, label: t(`itemReview.places.${value}`) }))}
        allowDeselect={false}
      />
      {intoPlan && (
        <>
          <PlanPicker projectId={target.projectId} label={t("itemReview.plan")} value={plan} onChange={(name) => { onChange({ ...said, plan: name }); }} />
          <NumberInput size="xs" label={t("itemReview.position")} description={t("itemReview.positionHint")} value={position} onChange={(value) => { onChange({ ...said, position: value }); }} min={1} allowDecimal={false} allowNegative={false} />
        </>
      )}
      <Group gap="xs" justify="flex-end">
        {lacking !== null && (
          <Text size="xs" c="dimmed">
            {t(`itemReview.lacks.${lacking}`)}
          </Text>
        )}
        <Button size="compact-sm" variant="default" onClick={onClose}>
          {t("itemReview.cancel")}
        </Button>
        <Button size="compact-sm" color="orange" loading={send.isPending} disabled={lacking !== null} onClick={sendBack}>
          {t("itemReview.sendBackConfirm")}
        </Button>
      </Group>
      <Failure error={send.error} />
    </Stack>
  );
};

/**
 * What was decided about a finished item, and the way to decide: accept it, or send it back with
 * a reason to the place chosen. Every time it was sent back stays listed, in order.
 */
export const ReviewBar = ({ target, review, canWrite, running }: Readonly<{ target: ReviewTarget; review: ItemReview | null; canWrite: boolean; /** Whether the shift runs, so a revision can still join it. */ running: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const who = useWho();
  const wentTo = useWentTo();
  const accept = useReviewAction(target);
  const [sending, setSending] = useState(false);
  const [revision, setRevision] = useState(NO_REVISION);
  const standing = review?.standing ?? REVIEW_STANDINGS.waiting;
  const verdicts = review?.verdicts ?? [];
  const beginSending = () => {
    // A refusal of the other choice says nothing about this one.
    accept.reset();
    setSending(true);
  };
  return (
    <Paper withBorder radius="md" p="sm" data-testid="receipt-review" data-standing={standing}>
      <Stack gap="xs">
        <Group justify="space-between" gap="xs">
          <Group gap="xs">
            <Text size="sm" fw={600}>
              {t("itemReview.title")}
            </Text>
            <Badge variant="light" color={STANDING_COLOURS[standing]}>
              {t(`itemReview.standings.${standing}`)}
            </Badge>
            {(review?.open ?? 0) > 0 && (
              <Badge variant="outline" color="orange">
                {t("itemReview.openComments", { count: review?.open ?? 0 })}
              </Badge>
            )}
          </Group>
          {canWrite && !sending && (
            <Group gap="xs">
              <Button size="compact-sm" variant="default" disabled={accept.isPending} onClick={beginSending}>
                {t("itemReview.sendBack")}
              </Button>
              {standing !== REVIEW_STANDINGS.reviewed && (
                <Button size="compact-sm" loading={accept.isPending} onClick={() => { accept.mutate({ action: "accept" }); }}>
                  {t("itemReview.accept")}
                </Button>
              )}
            </Group>
          )}
        </Group>
        {withKeys(verdicts, (verdict) => `${verdict.verdict} ${verdict.by} ${verdict.at}`).map(({ key, item: verdict }) => (
          <Text key={key} size="xs" c="dimmed" data-testid="review-verdict" data-verdict={verdict.verdict} style={{ overflowWrap: "anywhere" }}>
            {verdict.verdict === "accepted"
              ? t("itemReview.acceptedBy", { who: who(verdict), when: format.span(verdict.at) })
              : t("itemReview.sentBackBy", { who: who(verdict), when: format.span(verdict.at), reason: verdict.reason, to: wentTo(verdict.to) })}
          </Text>
        ))}
        {sending && (
          <SendBackForm
            target={target}
            running={running}
            said={revision}
            onChange={setRevision}
            onClose={() => { setSending(false); }}
            onSent={() => { setSending(false); setRevision(NO_REVISION); }}
          />
        )}
        <Failure error={accept.error} />
      </Stack>
    </Paper>
  );
};
