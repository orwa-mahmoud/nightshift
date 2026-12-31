import { REVIEW_ABOUTS, REVIEW_EDIT_STATES, REVIEW_STATES, type ReviewAbout, type ReviewEdit, type ReviewFinding, type ReviewPlace, type ReviewResponse } from "@contracts/told";
import { SESSION_PURPOSES } from "@contracts/chat";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { ListRow } from "../ui/listed";
import { ActionIcon, Badge, Button, Code, Group, Loader, Stack, Text, Tooltip } from "@mantine/core";
import { useFailureText } from "@shared/api/failure";
import { useChatPanel } from "@shared/chat/panel";
import { useFormat } from "@shared/format";
import { usePathInWords } from "@shared/projects/use-shown-path";
import { ConfirmDialog } from "@shared/ui/ConfirmButton";
import { Dialog } from "@shared/ui/Dialog";
import { PathText } from "@shared/ui/PathText";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { IconCheck, IconListSearch, IconMessages } from "@tabler/icons-react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { acceptEdit, refreshTold, useReview } from "./api";
import classes from "./told.module.css";

const ABOUT_COLORS: Readonly<Record<ReviewAbout, string>> = {
  [REVIEW_ABOUTS.overlap]: "blue",
  [REVIEW_ABOUTS.contradiction]: "red",
  [REVIEW_ABOUTS.outdated]: "orange",
};

const placeKey = ({ path, from, to }: ReviewPlace): string => `${path}:${String(from)}-${String(to)}`;

/** A file and its lines, with what they say. */
const Passage = ({ place, label, className }: Readonly<{ place: ReviewPlace; label?: string; className?: string | undefined }>) => {
  const { t } = useTranslation(NAMESPACES.told);
  const format = useFormat();
  const { path, from, to, words } = place;
  return (
    <Stack gap={2}>
      <Group gap={6} wrap="nowrap">
        {label !== undefined && (
          <Text size="xs" fw={600} style={{ whiteSpace: "nowrap" }}>
            {label}
          </Text>
        )}
        <PathText path={path} size="xs" c="dimmed" />
        <Text size="xs" c="dimmed" style={{ whiteSpace: "nowrap" }}>
          {from === to ? t("review.line", { line: format.number(from) }) : t("review.lines", { from: format.number(from), to: format.number(to) })}
        </Text>
      </Group>
      <Code block className={`${classes.passage ?? ""} ${className ?? ""}`} dir="auto" tabIndex={0}>
        {words}
      </Code>
    </Stack>
  );
};

/** One proposed edit: what goes, what comes in its place, and the person's yes. */
const EditCard = ({ sessionId, edit }: Readonly<{ sessionId: string; edit: ReviewEdit }>) => {
  const { t } = useTranslation(NAMESPACES.told);
  const failure = useFailureText();
  const inWords = usePathInWords();
  const queryClient = useQueryClient();
  const [asking, setAsking] = useState(false);
  const accept = useMutation({
    mutationFn: () => acceptEdit(sessionId, edit.key),
    onSuccess: async (review) => {
      queryClient.setQueryData<ReviewResponse>(QUERY_KEYS.toldReview(sessionId), review);
      await refreshTold(queryClient);
    },
  });
  const isDeletion = edit.new.trim() === "";
  return (
    <Stack gap={6} className={classes.edit ?? ""} data-testid="review-edit" data-state={edit.state}>
      <Passage place={edit} label={t(isDeletion ? "review.remove" : "review.replace")} className={classes.gone} />
      {!isDeletion && (
        <Stack gap={2}>
          <Text size="xs" fw={600}>
            {t("review.with")}
          </Text>
          <Code block className={`${classes.passage ?? ""} ${classes.come ?? ""}`} dir="auto" tabIndex={0}>
            {edit.new}
          </Code>
        </Stack>
      )}
      {accept.isError && (
        <Text size="xs" c="red" role="alert">
          {failure(accept.error)}
        </Text>
      )}
      {edit.state === REVIEW_EDIT_STATES.accepted && (
        <Text size="xs" c="teal" role="status">
          {t("review.accepted")}
        </Text>
      )}
      {edit.state === REVIEW_EDIT_STATES.moved && (
        <Text size="xs" c="dimmed" role="note">
          {t("review.moved")}
        </Text>
      )}
      {edit.state === REVIEW_EDIT_STATES.open && (
        <Button size="compact-sm" variant="light" leftSection={<IconCheck size={14} />} style={{ alignSelf: "flex-start" }} loading={accept.isPending} onClick={() => { if (edit.deletesFile) setAsking(true); else accept.mutate(); }}>
          {t(edit.deletesFile ? "review.acceptDelete" : "review.accept")}
        </Button>
      )}
      <ConfirmDialog
        opened={asking}
        title={t("review.deleteTitle")}
        body={t("review.deleteBody", { path: inWords(edit.path) })}
        action={t("actions.delete")}
        onClose={() => { setAsking(false); }}
        onConfirm={() => { accept.mutate(); }}
      />
    </Stack>
  );
};

const FindingCard = ({ sessionId, finding }: Readonly<{ sessionId: string; finding: ReviewFinding }>) => {
  const { t } = useTranslation(NAMESPACES.told);
  const edited = new Set(finding.edits.map(placeKey));
  // A passage an edit replaces is shown with that edit.
  const beside = finding.places.filter((place) => !edited.has(placeKey(place)));
  return (
    <ListRow testId="review-finding" gap="xs" data-about={finding.about}>
      <Badge size="sm" variant="light" tt="none" color={ABOUT_COLORS[finding.about]} style={{ alignSelf: "flex-start" }}>
        {t(`review.abouts.${finding.about}`)}
      </Badge>
      <Text size="sm" dir="auto">
        {finding.says}
      </Text>
      {beside.map((place) => (
        <Passage key={placeKey(place)} place={place} />
      ))}
      {finding.edits.map((edit) => (
        <EditCard key={edit.key} sessionId={sessionId} edit={edit} />
      ))}
      {finding.edits.length === 0 && (
        <Text size="xs" c="dimmed">
          {t("review.noEdit")}
        </Text>
      )}
    </ListRow>
  );
};

const Findings = ({ sessionId, review }: Readonly<{ sessionId: string; review: ReviewResponse }>) => {
  const { t } = useTranslation(NAMESPACES.told);
  const format = useFormat();
  const { state, findings, texts } = review;
  if (state === REVIEW_STATES.reading) {
    return (
      <Group gap="sm" wrap="nowrap" role="status">
        <Loader size="sm" />
        <Text size="sm">{t("review.reading", { texts: format.number(texts) })}</Text>
      </Group>
    );
  }
  if (state === REVIEW_STATES.nothing) return <Text size="sm" role="alert">{t("review.nothing")}</Text>;
  if (findings.length === 0) return <StateView state={{ kind: "empty", icon: IconCheck, title: t("review.cleanTitle"), message: t("review.clean", { texts: format.number(texts) }) }} />;
  return (
    <Stack gap="md">
      <Text size="sm" c="dimmed">
        {t("review.unchanged")}
      </Text>
      {findings.map((finding, index) => (
        // A finding has no name of its own, and their order does not change.
        <FindingCard key={`${String(index)}:${finding.says}`} sessionId={sessionId} finding={finding} />
      ))}
    </Stack>
  );
};

const FindingsBody = ({ sessionId, onLeave }: Readonly<{ sessionId: string; onLeave?: (() => void) | undefined }>) => {
  const { t } = useTranslation(NAMESPACES.told);
  const review = useReview(sessionId);
  const panel = useChatPanel();
  return (
    <Stack gap="md">
      {onLeave !== undefined && (
        <Button size="compact-sm" variant="subtle" leftSection={<IconMessages size={14} />} style={{ alignSelf: "flex-start" }} onClick={() => { panel.open({ sessionId, purpose: SESSION_PURPOSES.audit }); onLeave(); }}>
          {t("review.openConversation")}
        </Button>
      )}
      <QueryState isPending={review.isPending} error={review.error} hasData={review.data !== undefined} onRetry={() => void review.refetch()}>
        {review.data !== undefined && <Findings sessionId={sessionId} review={review.data} />}
      </QueryState>
    </Stack>
  );
};

/** What the reviewer of the conversation `sessionId` found; `onLeave` offers the way to that conversation. */
export const FindingsDialog = ({ sessionId, onClose, onLeave }: Readonly<{ sessionId: string | null; onClose: () => void; onLeave?: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.told);
  return (
    <Dialog opened={sessionId !== null} onClose={onClose} title={t("review.findings")} size="xl">
      {sessionId !== null && <FindingsBody sessionId={sessionId} onLeave={onLeave} />}
    </Dialog>
  );
};

/** Opens the findings from the reviewer's own conversation. */
export const FindingsButton = ({ sessionId }: Readonly<{ sessionId: string }>) => {
  const { t } = useTranslation(NAMESPACES.told);
  const [opened, setOpened] = useState(false);
  return (
    <>
      <Tooltip label={t("review.findings")}>
        <ActionIcon variant="subtle" color="gray" aria-label={t("review.findings")} onClick={() => { setOpened(true); }}>
          <IconListSearch size={16} />
        </ActionIcon>
      </Tooltip>
      <FindingsDialog sessionId={opened ? sessionId : null} onClose={() => { setOpened(false); }} />
    </>
  );
};
