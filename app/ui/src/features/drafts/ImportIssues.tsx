import type { GithubIssue, IssuesBroughtIn, IssuesResponse } from "@contracts/drafts";
import { NAMESPACES } from "@core/constants";
import { toggled } from "@core/lists";
import { Alert, Anchor, Badge, Blockquote, Button, Checkbox, Group, ScrollArea, Spoiler, Stack, Text, TextInput } from "@mantine/core";
import { useFormat } from "@shared/format";
import { useFailureText } from "@shared/api/failure";
import { useActionClick } from "@shared/catalog/use-action-click";
import { ChooseAll } from "@shared/ui/ChooseAll";
import { Dialog } from "@shared/ui/Dialog";
import { DialogFooter } from "@shared/ui/DialogFooter";
import { FindField, isFound } from "@shared/ui/FindField";
import { useMutation } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { readIssues, useOpenIssues } from "./api";
import { ISSUE_ACTIONS } from "./IssueActions";

/** About eight lines of an issue; the rest opens in place. */
const FOLDED_HEIGHT = 180;
const LIST_HEIGHT = 280;
/** How many issues are read at once. */
const MOST = 50;

/** An issue as the list names it. */
const issueName = (issue: GithubIssue): string => `#${String(issue.number)} ${issue.title}`;

/** The issues the text field names, split at spaces and at the commas of every language. */
const namedIn = (text: string): readonly string[] => [...new Set(text.split(/[\s,،，、]+/).filter((part) => part !== ""))];

/** The issues chosen so far: as the person typed them, and picked from the list by address. */
interface Choice {
  readonly text: string;
  readonly picked: readonly string[];
}

/** Picks from the project's open issues, or names any others. */
const Choose = ({ projectId, choice, onChoose, onRead }: Readonly<{ projectId: string; choice: Choice; onChoose: (choice: Choice) => void; onRead: (found: IssuesResponse) => void }>) => {
  const { t } = useTranslation(NAMESPACES.drafts);
  const { t: tCommon } = useTranslation();
  const format = useFormat();
  const failureText = useFailureText();
  const open = useOpenIssues(projectId, true);
  const [sought, setSought] = useState("");
  const { text, picked } = choice;
  const wanted = [...new Set([...picked, ...namedIn(text)])];
  const reading = useMutation({ mutationFn: () => readIssues(projectId, wanted), onSuccess: onRead });
  const issues = open.data?.issues ?? [];
  const shown = issues.filter((issue) => isFound(sought, [issueName(issue), ...issue.labels]));
  /** The ones listed now that can be chosen: a search narrows them, and an issue that is a draft already is left out. */
  const free = shown.filter((issue) => issue.already === null).map((issue) => issue.url);
  /** What keeps the chosen ones from being read; null when nothing does. */
  const wrong = (): string | null => {
    if (wanted.length === 0) return t("issues.chooseFirst");
    return wanted.length > MOST ? t("issues.tooMany", { number: wanted.length, max: MOST }) : null;
  };
  const isReady = wrong() === null;
  return (
    <form onSubmit={(event) => { event.preventDefault(); if (isReady && !reading.isPending) reading.mutate(); }} noValidate>
      <Stack gap="md" data-testid="choose-issues">
        <TextInput label={t("issues.name")} description={t("issues.nameHint")} value={text} onChange={(event) => { onChoose({ ...choice, text: event.currentTarget.value }); }} dir="ltr" data-autofocus />
        {open.isPending && <Text size="sm" c="dimmed">{t("issues.reading")}</Text>}
        {open.data?.repository === null && <Text size="sm" c="dimmed">{t("issues.noRepository")}</Text>}
        {open.data?.repository != null && (
          <Stack gap="xs">
            <Text size="sm" fw={600}>{t("issues.open", { repository: open.data.repository })}</Text>
            <FindField label={t("issues.find")} count={issues.length} value={sought} onChange={setSought} />
            {shown.length === 0 ? (
              <Text size="sm" c="dimmed">{issues.length === 0 ? t("issues.noneOpen") : tCommon("states.noMatch")}</Text>
            ) : (
              <>
              <ChooseAll all={free} chosen={picked} onChange={(urls) => { onChoose({ ...choice, picked: [...picked.filter((url) => !free.includes(url)), ...urls] }); }} />
              <ScrollArea.Autosize mah={LIST_HEIGHT}>
                <Stack gap={6}>
                  {shown.map((issue) => (
                    <Checkbox
                      key={issue.url}
                      label={<bdi>{issueName(issue)}</bdi>}
                      description={issue.already === null ? format.names(issue.labels) : t("issues.already", { title: issue.already })}
                      disabled={issue.already !== null}
                      checked={picked.includes(issue.url)}
                      onChange={(event) => { onChoose({ ...choice, picked: toggled(picked, issue.url, event.currentTarget.checked) }); }}
                    />
                  ))}
                </Stack>
              </ScrollArea.Autosize>
              </>
            )}
          </Stack>
        )}
        <DialogFooter
          note={
            <>
              {[{ of: "open", error: open.error }, { of: "reading", error: reading.error }].map(({ of, error }) => error !== null && (
                <Alert key={of} color="orange" variant="light" role="alert">{failureText(error)}</Alert>
              ))}
            </>
          }
        >
          {!isReady && <Text size="xs" c="dimmed">{wrong()}</Text>}
          <Button type="submit" loading={reading.isPending} disabled={!isReady}>
            {t("issues.show", { number: wanted.length })}
          </Button>
        </DialogFooter>
      </Stack>
    </form>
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
          <Text size="sm" fw={600} dir="auto" style={{ overflowWrap: "anywhere" }}>{issue.title}</Text>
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
const Review = ({ projectId, found, onBack, onDone }: Readonly<{ projectId: string; found: IssuesResponse; onBack: () => void; onDone: (titles: readonly string[]) => void }>) => {
  const { t } = useTranslation(NAMESPACES.drafts);
  const { t: tCommon } = useTranslation();
  const format = useFormat();
  // One issue named in two ways is one draft.
  const issues = [...new Map(found.issues.flatMap(({ issue }) => (issue === null ? [] : [[issue.url, issue] as const]))).values()];
  const missing = found.issues.filter(({ issue }) => issue === null).map(({ said }) => said);
  const [chosen, setChosen] = useState<readonly string[]>(issues.filter((issue) => issue.open && issue.already === null).map((issue) => issue.url));
  const adding = useActionClick(ISSUE_ACTIONS.bringIn, (result) => { onDone((result as IssuesBroughtIn).titles); });
  const isNew = issues.some((issue) => issue.already === null);
  return (
    <Stack gap="md" data-testid="review-issues">
      <Text size="sm" c="dimmed">{t("issues.quoted")}</Text>
      {missing.length > 0 && <Alert color="orange" variant="light">{t("issues.missing", { names: format.names(missing) })}</Alert>}
      <ChooseAll all={issues.filter((issue) => issue.already === null).map((issue) => issue.url)} chosen={chosen} onChange={setChosen} />
      {issues.map((issue) => <Shown key={issue.url} issue={issue} chosen={chosen.includes(issue.url)} onChoose={(on) => { setChosen((now) => toggled(now, issue.url, on)); }} />)}
      <DialogFooter note={adding.problem !== null && <Alert color="red" variant="light" role="alert">{adding.problem}</Alert>}>
        {chosen.length === 0 && <Text size="xs" c="dimmed">{t(isNew ? "issues.chooseToAdd" : "issues.nothingToAdd")}</Text>}
        <Button variant="default" onClick={onBack} disabled={adding.pending}>{tCommon("actions.back")}</Button>
        <Button loading={adding.pending} disabled={chosen.length === 0} onClick={() => { adding.send({ projectId, issues: chosen }); }}>
          {t("issues.add", { number: chosen.length })}
        </Button>
      </DialogFooter>
    </Stack>
  );
};

/** Brings GitHub issues in as drafts: named or picked, then shown whole, then added. */
export const ImportIssues = ({ projectId, onClose, onAdded }: Readonly<{ projectId: string; onClose: () => void; /** Told the titles of the drafts that were made. */ onAdded: (titles: readonly string[]) => void }>) => {
  const { t } = useTranslation(NAMESPACES.drafts);
  // Kept while the issues are looked at, so going back finds what was chosen.
  const [choice, setChoice] = useState<Choice>({ text: "", picked: [] });
  const [found, setFound] = useState<IssuesResponse | null>(null);
  return (
    <Dialog opened onClose={onClose} title={t("issues.title")} size="lg">
      {found === null ? <Choose projectId={projectId} choice={choice} onChoose={setChoice} onRead={setFound} /> : <Review projectId={projectId} found={found} onBack={() => { setFound(null); }} onDone={onAdded} />}
    </Dialog>
  );
};
