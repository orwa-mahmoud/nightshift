import type { CommentKind, ItemReview, ReceiptComment, ReviewAction, ReviewResponse, RevisionPlace } from "@contracts/shifts";
import { COMMENT_KINDS, REVIEW_STANDINGS, REVISION_PLACES, SHIFT_PATHS } from "@contracts/shifts";
import { SHIPPED_COMMENT_KIND } from "@contracts/settings";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Badge, Button, Code, Group, NumberInput, Paper, Select, Stack, Text, Textarea } from "@mantine/core";
import { errorCodeOf, sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { useFormat } from "@shared/format";
import { usePlans } from "@shared/plans/use-plans";
import { useSettings } from "@shared/settings/use-settings";
import { withKeys } from "@shared/ui/keys";
import { IconMessagePlus } from "@tabler/icons-react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";

/** The longest piece of a line a comment quotes as what it is about. */
const QUOTED_MAX = 120;

const STANDING_COLOURS = { [REVIEW_STANDINGS.waiting]: "gray", [REVIEW_STANDINGS.reviewed]: "teal", [REVIEW_STANDINGS.sentBack]: "orange" } as const;
const KIND_COLOURS = { [COMMENT_KINDS.note]: "gray", [COMMENT_KINDS.question]: "blue", [COMMENT_KINDS.request]: "grape" } as const;

export interface ReviewTarget {
  readonly projectId: string;
  readonly shiftId: string;
  readonly receiptId: string;
}

/** Sends one review action for a receipt's item, and has the shift read again so every count follows. */
const useReviewAction = ({ projectId, shiftId, receiptId }: ReviewTarget) => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (action: ReviewAction) => sendJson<ReviewResponse>(fillPath(SHIFT_PATHS.receiptReview, { projectId, shiftId, receiptId }), "POST", action),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: QUERY_KEYS.shift(projectId, shiftId) }),
  });
};

const Failure = ({ error }: Readonly<{ error: unknown }>) => {
  const { t } = useTranslation();
  if (error === null) return null;
  return (
    <Text size="xs" c="red" role="alert">
      {t(`errors.${errorCodeOf(error)}`)}
    </Text>
  );
};

/** Where a comment stands: a note is kept; a question or request is open until the agent answers it, then resolved. */
const commentState = (comment: ReceiptComment): "kept" | "open" | "resolved" => {
  if (comment.kind === COMMENT_KINDS.note) return "kept";
  return comment.open ? "open" : "resolved";
};

/** One comment with what the agent answered under it. */
const Comment = ({ comment }: Readonly<{ comment: ReceiptComment }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const state = commentState(comment);
  return (
    <Paper withBorder radius="md" p="xs" data-testid="receipt-comment" data-kind={comment.kind} data-state={state}>
      <Stack gap={4}>
        <Group gap="xs" wrap="nowrap">
          <Badge size="xs" variant="light" color={KIND_COLOURS[comment.kind]}>
            {t(`itemReview.kinds.${comment.kind}`)}
          </Badge>
          <Text size="xs" c="dimmed" style={{ flex: 1, minWidth: 0 }} truncate>
            {comment.by} · {format.span(comment.at)}
          </Text>
          {comment.kind !== COMMENT_KINDS.note && (
            <Badge size="xs" variant="outline" color={comment.open ? "orange" : "teal"}>
              {t(`itemReview.states.${state}`)}
            </Badge>
          )}
        </Group>
        <Text size="sm" style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>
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
            <Text size="sm" style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>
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

/**
 * The comments on one section of a receipt, and the way to add one: a note, a question or a
 * request, about the section, or about the line selected in it when one is.
 */
export const SectionComments = ({ target, heading, review, canWrite }: Readonly<{ target: ReviewTarget; heading: string; review: ItemReview | null; canWrite: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const settings = useSettings();
  const send = useReviewAction(target);
  const [draft, setDraft] = useState<{ on: string; text: string; kind: CommentKind | null } | null>(null);
  const comments = (review?.comments ?? []).filter((comment) => isOn(comment, heading));
  const defaultKind: CommentKind = settings.data?.settings.commentKind ?? SHIPPED_COMMENT_KIND;
  if (comments.length === 0 && !canWrite) return null;
  const begin = () => {
    // A line selected in the receipt is what the comment is about; with none, the section is.
    const picked = (window.getSelection()?.toString() ?? "").replace(/\s+/g, " ").trim().slice(0, QUOTED_MAX);
    setDraft({ on: picked === "" ? heading : `${heading} — ${picked}`, text: "", kind: null });
  };
  return (
    <Stack gap="xs" data-testid="section-comments" data-section={heading}>
      {comments.map((comment) => (
        <Comment key={comment.id} comment={comment} />
      ))}
      {canWrite && draft === null && (
        <Group justify="flex-end">
          <Button size="compact-xs" variant="subtle" color="gray" leftSection={<IconMessagePlus size={14} />} onClick={begin} aria-label={t("itemReview.commentOn", { section: heading })}>
            {t("itemReview.comment")}
          </Button>
        </Group>
      )}
      {draft !== null && (
        <Paper withBorder radius="md" p="xs" data-testid="comment-form">
          <Stack gap="xs">
            <Text size="xs" c="dimmed" style={{ overflowWrap: "anywhere" }}>
              {t("itemReview.about", { on: draft.on })}
            </Text>
            <Select
              size="xs"
              label={t("itemReview.kind")}
              value={draft.kind ?? defaultKind}
              onChange={(value) => { setDraft({ ...draft, kind: Object.values(COMMENT_KINDS).find((kind) => kind === value) ?? defaultKind }); }}
              data={Object.values(COMMENT_KINDS).map((kind) => ({ value: kind, label: t(`itemReview.kindChoices.${kind}`) }))}
              allowDeselect={false}
            />
            <Textarea aria-label={t("itemReview.text")} placeholder={t("itemReview.text")} value={draft.text} onChange={(event) => { setDraft({ ...draft, text: event.currentTarget.value }); }} autosize minRows={2} maxRows={8} />
            <Group gap="xs" justify="flex-end">
              <Button size="compact-xs" variant="default" onClick={() => { setDraft(null); }}>
                {t("itemReview.cancel")}
              </Button>
              <Button
                size="compact-xs"
                loading={send.isPending}
                disabled={draft.text.trim() === ""}
                onClick={() => { send.mutate({ action: "comment", kind: draft.kind ?? defaultKind, on: draft.on, text: draft.text.trim() }, { onSuccess: () => { setDraft(null); } }); }}
              >
                {t("itemReview.send")}
              </Button>
            </Group>
            <Failure error={send.error} />
          </Stack>
        </Paper>
      )}
    </Stack>
  );
};

/**
 * What was decided about a finished item, and the way to decide: accept it, or send it back with
 * a reason to the place chosen. Every time it was sent back stays listed, in order.
 */
export const ReviewBar = ({ target, review, canWrite }: Readonly<{ target: ReviewTarget; review: ItemReview | null; canWrite: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const send = useReviewAction(target);
  const [sending, setSending] = useState(false);
  const [reason, setReason] = useState("");
  const [place, setPlace] = useState<RevisionPlace>(REVISION_PLACES.next);
  const [plan, setPlan] = useState<string | null>(null);
  const [position, setPosition] = useState<number | string>("");
  const plans = usePlans(target.projectId, sending && place === REVISION_PLACES.plan);
  const standing = review?.standing ?? REVIEW_STANDINGS.waiting;
  const verdicts = review?.verdicts ?? [];
  const ready = reason.trim() !== "" && (place !== REVISION_PLACES.plan || plan !== null);
  const sendBack = () => {
    send.mutate(
      {
        action: "send-back",
        reason: reason.trim(),
        to: place,
        ...(place === REVISION_PLACES.plan && plan !== null ? { plan } : {}),
        ...(place === REVISION_PLACES.plan && typeof position === "number" && position >= 1 ? { place: position } : {}),
      },
      { onSuccess: () => {
        setSending(false);
        setReason("");
      } },
    );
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
              <Button size="compact-sm" variant="default" onClick={() => { setSending(true); }}>
                {t("itemReview.sendBack")}
              </Button>
              <Button size="compact-sm" loading={send.isPending} onClick={() => { send.mutate({ action: "accept" }); }}>
                {t("itemReview.accept")}
              </Button>
            </Group>
          )}
        </Group>
        {withKeys(verdicts, (verdict) => `${verdict.verdict} ${verdict.by} ${verdict.at}`).map(({ key, item: verdict }) => (
          <Text key={key} size="xs" c="dimmed" data-testid="review-verdict" data-verdict={verdict.verdict} style={{ overflowWrap: "anywhere" }}>
            {verdict.verdict === "accepted"
              ? t("itemReview.acceptedBy", { who: verdict.by, when: format.span(verdict.at) })
              : t("itemReview.sentBackBy", { who: verdict.by, when: format.span(verdict.at), reason: verdict.reason, to: verdict.to, revision: verdict.revision })}
          </Text>
        ))}
        {sending && (
          <Stack gap="xs" data-testid="send-back-form">
            <Textarea label={t("itemReview.reason")} description={t("itemReview.reasonHint")} value={reason} onChange={(event) => { setReason(event.currentTarget.value); }} autosize minRows={2} maxRows={8} />
            <Select
              size="xs"
              label={t("itemReview.where")}
              value={place}
              onChange={(value) => { setPlace(Object.values(REVISION_PLACES).find((candidate) => candidate === value) ?? REVISION_PLACES.next); }}
              data={Object.values(REVISION_PLACES).map((value) => ({ value, label: t(`itemReview.places.${value}`) }))}
              allowDeselect={false}
            />
            {place === REVISION_PLACES.plan && (
              <Group gap="xs" grow>
                <Select size="xs" label={t("itemReview.plan")} value={plan} onChange={setPlan} data={(plans.data?.plans ?? []).map((candidate) => candidate.name)} searchable />
                <NumberInput size="xs" label={t("itemReview.position")} description={t("itemReview.positionHint")} value={position} onChange={setPosition} min={1} allowDecimal={false} allowNegative={false} />
              </Group>
            )}
            <Group gap="xs" justify="flex-end">
              <Button size="compact-sm" variant="default" onClick={() => { setSending(false); }}>
                {t("itemReview.cancel")}
              </Button>
              <Button size="compact-sm" color="orange" loading={send.isPending} disabled={!ready} onClick={sendBack}>
                {t("itemReview.sendBackConfirm")}
              </Button>
            </Group>
          </Stack>
        )}
        <Failure error={send.error} />
      </Stack>
    </Paper>
  );
};
