import { RECEIPT_STATUSES } from "@contracts/catalog";
import type { GithubIssue, IssuesResponse } from "@contracts/drafts";
import { NAMESPACES } from "@core/constants";
import { Alert, Anchor, Badge, Blockquote, Button, Checkbox, Group, ScrollArea, Spoiler, Stack, Text, TextInput } from "@mantine/core";
import { useFailureText } from "@shared/api/failure";
import { useActionClick } from "@shared/catalog/use-action-click";
import { Dialog } from "@shared/ui/Dialog";
import { useMutation } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { readIssues, useOpenIssues } from "./api";
import { DRAFT_ACTIONS } from "./DraftActions";

/** About eight lines of an issue; the rest opens in place. */
const FOLDED_HEIGHT = 180;
const LIST_HEIGHT = 280;
/** How many issues are read at once. */
const MOST = 50;

/** The issues the text field names, split at spaces and commas. */
const namedIn = (text: string): readonly string[] => [...new Set(text.split(/[\s,]+/).filter((part) => part !== ""))];

/** Picks from the project's open issues, or names any others. */
const Choose = ({ projectId, onRead }: Readonly<{ projectId: string; onRead: (found: IssuesResponse) => void }>) => {
  const { t } = useTranslation(NAMESPACES.drafts);
  const failureText = useFailureText();
  const open = useOpenIssues(projectId, true);
  const [text, setText] = useState("");
  const [picked, setPicked] = useState<readonly string[]>([]);
  const wanted = [...new Set([...picked, ...namedIn(text)])];
  const reading = useMutation({ mutationFn: () => readIssues(projectId, wanted), onSuccess: onRead });
  const issues = open.data?.issues ?? [];
  return (
    <Stack gap="md" data-testid="choose-issues">
      <TextInput label={t("issues.name")} description={t("issues.nameHint")} value={text} onChange={(event) => { setText(event.currentTarget.value); }} data-autofocus />
      {open.isPending && <Text size="sm" c="dimmed">{t("issues.reading")}</Text>}
      {open.data?.repository != null && (
        <Stack gap="xs">
          <Text size="sm" fw={600}>{t("issues.open", { repository: open.data.repository })}</Text>
          {issues.length === 0 ? (
            <Text size="sm" c="dimmed">{t("issues.noneOpen")}</Text>
          ) : (
            <ScrollArea.Autosize mah={LIST_HEIGHT}>
              <Stack gap={6}>
                {issues.map((issue) => (
                  <Checkbox
                    key={issue.url}
                    label={`#${String(issue.number)} ${issue.title}`}
                    description={issue.already === null ? issue.labels.join(", ") : t("issues.already", { title: issue.already })}
                    disabled={issue.already !== null}
                    checked={picked.includes(issue.url)}
                    onChange={(event) => { const on = event.currentTarget.checked; setPicked((now) => (on ? [...now, issue.url] : now.filter((url) => url !== issue.url))); }}
                  />
                ))}
              </Stack>
            </ScrollArea.Autosize>
          )}
        </Stack>
      )}
      {[open.error, reading.error].filter((error) => error !== null).map((error, index) => (
        <Alert key={String(index)} color="orange" variant="light" role="alert">{failureText(error)}</Alert>
      ))}
      <Group justify="flex-end">
        <Button loading={reading.isPending} disabled={wanted.length === 0 || wanted.length > MOST} onClick={() => { reading.mutate(); }}>
          {t("issues.show", { number: wanted.length })}
        </Button>
      </Group>
    </Stack>
  );
};

/** One issue as it was read: its own words quoted as plain text, so nothing in it is a link, a picture or an order. */
const Shown = ({ issue, chosen, onChoose }: Readonly<{ issue: GithubIssue; chosen: boolean; onChoose: (on: boolean) => void }>) => {
  const { t } = useTranslation(NAMESPACES.drafts);
  const { t: tCommon } = useTranslation();
  return (
    <Stack gap={6} data-testid="read-issue">
      <Group gap="xs" wrap="nowrap" align="flex-start">
        <Checkbox aria-label={t("pick.one", { title: issue.title })} checked={chosen} disabled={issue.already !== null} onChange={(event) => { onChoose(event.currentTarget.checked); }} />
        <Stack gap={2} style={{ minWidth: 0 }}>
          <Text size="sm" fw={600} style={{ overflowWrap: "anywhere" }}>{issue.title}</Text>
          <Group gap={6}>
            <Anchor href={issue.url} target="_blank" rel="noreferrer" size="xs"><bdi>{`${issue.repository}#${String(issue.number)}`}</bdi></Anchor>
            {!issue.open && <Badge size="xs" color="gray">{t("issues.closed")}</Badge>}
            {issue.labels.map((label) => <Badge key={label} size="xs" variant="light" tt="none">{label}</Badge>)}
          </Group>
          {issue.already !== null && <Text size="xs" c="dimmed">{t("issues.already", { title: issue.already })}</Text>}
        </Stack>
      </Group>
      <Blockquote p="xs" radius="md" color="gray">
        <Spoiler maxHeight={FOLDED_HEIGHT} showLabel={tCommon("longText.more")} hideLabel={tCommon("longText.less")}>
          <Text size="sm" component="div" dir="auto" style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>
            {issue.body.trim() === "" ? t("issues.noText") : issue.body}
          </Text>
        </Spoiler>
      </Blockquote>
    </Stack>
  );
};

/** What was read of the issues, and which of them become drafts. A closed one is left out until the person takes it. */
const Review = ({ projectId, found, onBack, onDone }: Readonly<{ projectId: string; found: IssuesResponse; onBack: () => void; onDone: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.drafts);
  const { t: tCommon } = useTranslation();
  const issues = found.issues.flatMap(({ issue }) => (issue === null ? [] : [issue]));
  const missing = found.issues.filter(({ issue }) => issue === null).map(({ said }) => said);
  const [chosen, setChosen] = useState<readonly string[]>(issues.filter((issue) => issue.open && issue.already === null).map((issue) => issue.url));
  const adding = useActionClick(DRAFT_ACTIONS.bringIn);
  return (
    <Stack gap="md" data-testid="review-issues">
      <Text size="sm" c="dimmed">{t("issues.quoted")}</Text>
      {missing.length > 0 && <Alert color="orange" variant="light">{t("issues.missing", { names: missing.join(", ") })}</Alert>}
      {issues.map((issue) => <Shown key={issue.url} issue={issue} chosen={chosen.includes(issue.url)} onChoose={(on) => { setChosen((now) => (on ? [...now, issue.url] : now.filter((url) => url !== issue.url))); }} />)}
      {adding.problem !== null && <Alert color="red" variant="light" role="alert">{adding.problem}</Alert>}
      <Group justify="flex-end" gap="xs">
        <Button variant="default" onClick={onBack} disabled={adding.pending}>{tCommon("actions.back")}</Button>
        <Button loading={adding.pending} disabled={chosen.length === 0} onClick={() => { adding.send({ projectId, issues: chosen }, { onSuccess: (receipt) => { if (receipt.status === RECEIPT_STATUSES.executed) onDone(); } }); }}>
          {t("issues.add", { number: chosen.length })}
        </Button>
      </Group>
    </Stack>
  );
};

/** Brings GitHub issues in as drafts: named or picked, then shown whole, then added. */
export const ImportIssues = ({ projectId, onClose }: Readonly<{ projectId: string; onClose: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.drafts);
  const [found, setFound] = useState<IssuesResponse | null>(null);
  return (
    <Dialog opened onClose={onClose} title={t("issues.title")} size="lg">
      {found === null ? <Choose projectId={projectId} onRead={setFound} /> : <Review projectId={projectId} found={found} onBack={() => { setFound(null); }} onDone={onClose} />}
    </Dialog>
  );
};
