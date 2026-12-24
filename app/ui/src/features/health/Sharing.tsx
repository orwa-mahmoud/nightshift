import type { PulledChange, SharingCategoryState, SharingChangeAnswer, SharingChoice, SharingSetChoice, SharingState } from "@contracts/sharing";
import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import { FOLLOW_CATEGORY, SHARING_CHOICES } from "@contracts/sharing";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { leftToRight } from "@core/direction";
import { Alert, Button, Checkbox, Code, Group, NativeSelect, Stack, Text } from "@mantine/core";
import { useAction } from "@shared/catalog/context";
import { projectById, useProjects, useRecordsName } from "@shared/projects/use-projects";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { Trans, useTranslation } from "react-i18next";
import { acceptPulled, changeSharing, cleanRecords, readSharing, useSharing } from "./api";
import { pathInProject } from "./clean";
import { cleanable, NamingList } from "./NamingList";
import { Folded } from "@shared/ui/Folded";
import { Fold, Part, PathText, Row, SensitiveList, type Where } from "./parts";
import { RoomPanel } from "./Room";
import { type SharingSetting, pathsArgument, sharingSetArgument, shownChoice, targetsOf, withChoice } from "./sharing-choices";
import { useClick } from "@shared/catalog/use-click";
import { projectArguments } from "./health";
import { projectIdField } from "@shared/catalog/arguments";

const READ_KEY = "sharing.read";
const PREVIEW_KEY = "sharing.preview";
const APPLY_KEY = "sharing.apply";
const ACCEPT_KEY = "sharing.accept";
const CLEAN_KEY = "sharing.clean";

const CHOICES: readonly SharingChoice[] = Object.values(SHARING_CHOICES);
/** A path may also follow its category again; a category may not. */
const PATH_CHOICES: readonly SharingSetChoice[] = [FOLLOW_CATEGORY, ...CHOICES];

/** Paths, one per row, or a quiet "none". */
const PathList = ({ paths, where, testId }: Readonly<{ paths: readonly string[]; where: Where; testId: string }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  if (paths.length === 0) {
    return (
      <Text size="sm" c="dimmed">
        {t("sharing.nothing")}
      </Text>
    );
  }
  return (
    <Stack gap={4}>
      {paths.map((path) => (
        <Group key={path} data-testid={testId}>
          <PathText path={where(path)} />
        </Group>
      ))}
    </Stack>
  );
};

/** One category's choice, and, folded until a path has a choice of its own, each path it covers with Git's state and its choice. */
const CategoryChoice = ({ category, state, draft, where, disabled, onChoose }: Readonly<{ category: SharingCategoryState; state: SharingState; draft: readonly SharingSetting[]; where: Where; disabled: boolean; onChoose: (target: string, choice: SharingSetChoice) => void }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const name = t(`sharing.categories.${category.category}`);
  const label = (choice: SharingSetChoice) =>
    choice === FOLLOW_CATEGORY ? t("sharing.followsCategory", { choice: t(`sharing.choices.${category.choice}`) }) : t(`sharing.choices.${choice}`);
  const choiceSelect = (target: string, named: string, choices: readonly SharingSetChoice[]) => (
    <NativeSelect
      size="xs"
      style={{ flex: "none" }}
      aria-label={t("sharing.choiceFor", { name: named })}
      value={shownChoice(state, draft, target) ?? ""}
      disabled={disabled}
      data={choices.map((choice) => ({ value: choice, label: label(choice) }))}
      onChange={(event) => {
        const chosen = choices.find((choice) => choice === event.currentTarget.value);
        if (chosen !== undefined) onChoose(target, chosen);
      }}
    />
  );
  return (
    <Row testId="sharing-category">
      <Group justify="space-between" wrap="nowrap">
        <Text size="sm" fw={500}>
          {name}
        </Text>
        {choiceSelect(category.category, name, CHOICES)}
      </Group>
      {category.paths.length > 0 && (
        <Fold title={t("sharing.files", { count: category.paths.length })} startsOpen={category.paths.some((path) => path.ownChoice)}>
          <Stack gap={6}>
            {category.paths.map((path) => (
              <Group key={path.path} justify="space-between" gap="xs" wrap="nowrap" data-testid="sharing-path">
                <Group gap="xs" wrap="wrap" miw={0}>
                  <PathText path={where(path.path)} />
                  <Text size="xs" c="dimmed" data-testid="sharing-git">
                    {t(`sharing.git.${path.git}`)}
                  </Text>
                </Group>
                {choiceSelect(path.path, where(path.path), PATH_CHOICES)}
              </Group>
            ))}
          </Stack>
        </Fold>
      )}
    </Row>
  );
};

/** A managed ignore block, as lines. */
const Block = ({ title, lines }: Readonly<{ title: string; lines: readonly string[] }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  return (
    <Stack gap={2}>
      <Text size="xs" c="dimmed">
        {title}
      </Text>
      <Code block dir="ltr">
        {lines.length === 0 ? t("sharing.emptyBlock") : lines.join("\n")}
      </Code>
    </Stack>
  );
};

/** What the person chose to share and Git still leaves out, with the line that does it when one leaves out the whole folder. */
const Unshareable = ({ answer: { unshareable, leftOutBy }, where }: Readonly<{ answer: SharingChangeAnswer; where: Where }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  if (unshareable.length === 0) return null;
  return (
    <Alert color="yellow" variant="light" title={t("sharing.unshareable")} data-testid="sharing-unshareable">
      <Stack gap="xs">
        <PathList paths={unshareable} where={where} testId="sharing-unshareable-path" />
        <Text size="sm">
          {leftOutBy === null ? t("sharing.unshareableNote") : <Trans t={t} i18nKey="sharing.leftOutBy" values={{ line: leftToRight(leftOutBy.line), file: leftToRight(leftOutBy.file) }} components={{ code: <Code /> }} />}
        </Text>
      </Stack>
    </Alert>
  );
};

/** What a change would do, or did: what it shares and keeps, what Git still holds, and the managed block before and after. */
const ChangeView = ({ answer, where }: Readonly<{ answer: SharingChangeAnswer; where: Where }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  return (
    <Stack gap="sm" data-testid="sharing-change">
      <Part title={t("sharing.willShare")}>
        <PathList paths={answer.sharing} where={where} testId="sharing-will-share" />
      </Part>
      <Part title={t("sharing.willKeep")}>
        <PathList paths={answer.keeping} where={where} testId="sharing-will-keep" />
      </Part>
      {answer.stillTracked.length > 0 && (
        <Alert color="orange" variant="light" title={t("sharing.stillTracked")} data-testid="sharing-still-tracked">
          <Stack gap="xs">
            <PathList paths={answer.stillTracked} where={where} testId="sharing-tracked" />
            <Text size="sm">{t("sharing.stillTrackedNote")}</Text>
          </Stack>
        </Alert>
      )}
      <Unshareable answer={answer} where={where} />
      <SensitiveList testId="sharing-sensitive" paths={answer.sensitive} where={where} />
      <Fold title={t("sharing.managed")}>
        <Group grow align="flex-start">
          <Block title={t("sharing.managedBefore")} lines={answer.managedBefore} />
          <Block title={t("sharing.managedAfter")} lines={answer.managedAfter} />
        </Group>
      </Fold>
    </Stack>
  );
};

/** What an apply left in the index: tracked files the change did not choose to share. */
const AppliedView = ({ answer, where }: Readonly<{ answer: SharingChangeAnswer; where: Where }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  return (
    <Stack gap="xs" data-testid="sharing-applied">
      <Alert color="teal" variant="light" role="status">
        {t("sharing.applied")}
      </Alert>
      <Unshareable answer={answer} where={where} />
      {answer.unexpected.length === 0 ? (
        <Text size="sm" c="dimmed">
          {t("sharing.noUnexpected")}
        </Text>
      ) : (
        <Alert color="orange" variant="light" title={t("sharing.unexpected")} data-testid="sharing-unexpected">
          <Stack gap="xs">
            <PathList paths={answer.unexpected} where={where} testId="sharing-unexpected-path" />
            <Text size="sm">{t("sharing.unexpectedNote")}</Text>
          </Stack>
        </Alert>
      )}
      <SensitiveList testId="sharing-sensitive" paths={answer.sensitive} where={where} />
    </Stack>
  );
};

/** How much of a revision tells two of them apart on screen. */
const REVISION_SHOWN = 8;
const shortRevision = (revision: string): string => leftToRight(revision.slice(0, REVISION_SHOWN));

/** Pulled rules, plans and catalogs that changed since the person accepted them: data until accepted. */
const PulledList = ({ pulled, where, busy, onAccept }: Readonly<{ pulled: readonly PulledChange[]; where: Where; busy: boolean; onAccept: (paths: readonly string[]) => void }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const [chosen, setChosen] = useState<readonly string[]>([]);
  const picked = chosen.filter((path) => pulled.some((one) => one.path === path));
  return (
    <Part title={t("sharing.pulled")}>
      {pulled.length === 0 ? (
        <Text size="sm" c="dimmed">
          {t("sharing.noPulled")}
        </Text>
      ) : (
        <>
          <Text size="sm">{t("sharing.pulledIntro")}</Text>
          {pulled.map((one) => (
            <Row key={one.path} testId="sharing-pulled">
              <Checkbox
                label={t("sharing.acceptPath", { path: leftToRight(where(one.path)) })}
                checked={picked.includes(one.path)}
                onChange={(event) => {
                  const on = event.currentTarget.checked;
                  setChosen((before) => (on ? [...before, one.path] : before.filter((path) => path !== one.path)));
                }}
              />
              <Text size="xs" c="dimmed">
                {t(`sharing.categories.${one.category}`)} · {t("sharing.revision", { revision: shortRevision(one.revision) })} · {one.accepted === null ? t("sharing.neverAccepted") : t("sharing.acceptedRevision", { revision: shortRevision(one.accepted) })}
              </Text>
            </Row>
          ))}
          <Group>
            <Button size="xs" loading={busy} disabled={picked.length === 0} onClick={() => { onAccept(picked); }}>
              {t("sharing.accept")}
            </Button>
          </Group>
        </>
      )}
    </Part>
  );
};

/**
 * Classic Sharing: what the project shares through Git and what stays personal, a change previewed
 * before it is applied, the records that name the person's computer, the pulled instructions
 * waiting for acceptance, and the person's room.
 * Nothing here stages, untracks, commits, pushes or changes a remote.
 */
export const Sharing = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const queryClient = useQueryClient();
  const projects = useProjects();
  const sharing = useSharing(projectId);
  const { click, busy, error } = useClick();
  // Each says beside its own list why it did not run.
  const cleaning = useClick();
  const accepting = useClick();
  const [draft, setDraft] = useState<readonly SharingSetting[]>([]);
  const [preview, setPreview] = useState<{ set: readonly SharingSetting[]; answer: SharingChangeAnswer } | null>(null);
  const [applied, setApplied] = useState<SharingChangeAnswer | null>(null);
  const [accepted, setAccepted] = useState(false);
  const [cleaned, setCleaned] = useState(false);
  const listed = projectById(projects.data, projectId);
  const projectPath = listed?.path ?? null;
  const records = useRecordsName(projectId);
  const ignoreFile = records === undefined ? "the storage location's .gitignore" : `${records}/.gitignore`;
  const where: Where = (path) => pathInProject(projectPath, path);
  const state = sharing.data;
  const targets = state === undefined ? [] : targetsOf(state);
  const pulledPaths = (state?.pulled ?? []).map((one) => one.path);
  // A previewed change also says which of the records it would share name the computer, so they can be cleaned first.
  const naming = preview?.answer.naming ?? state?.naming ?? [];
  const cleanPaths = cleanable(naming);

  const project = projectIdField(projectId);
  const setSchema = {
    type: "array",
    minItems: 1,
    items: {
      type: "object",
      properties: { target: { type: "string", enum: targets, description: "A category or one of its paths." }, choice: { type: "string", enum: PATH_CHOICES, description: `${FOLLOW_CATEGORY} makes a path follow its category again; a category takes shared or personal.` } },
      required: ["target", "choice"],
      additionalProperties: false,
    },
  };
  const changeSchema = { type: "object", properties: { projectId: project, set: setSchema }, required: ["projectId", "set"], additionalProperties: false };
  const refresh = () => queryClient.invalidateQueries({ queryKey: QUERY_KEYS.sharing(projectId) });

  useAction(
    () => ({
      descriptor: {
        key: READ_KEY,
        kind: ACTION_KINDS.read,
        description: "Read the project's sharing: each category and path, shared or personal, what Git holds for it, links others cannot follow, sensitive paths that would be shared, shared records that name this computer by a path or a conversation's id, and pulled changes awaiting acceptance.",
        projectArgument: "projectId",
        arguments: projectArguments(projectId),
      },
      run: () => queryClient.query({ queryKey: QUERY_KEYS.sharing(projectId), queryFn: () => readSharing(projectId) }),
    }),
    [projectId, queryClient],
  );

  useAction(
    () => ({
      descriptor: {
        key: PREVIEW_KEY,
        kind: ACTION_KINDS.read,
        description: "Preview a change of sharing by category or path: Nightshift's ignore block before and after, what it newly shares or keeps personal, tracked paths Git keeps in history, sensitive paths, and the records it would share that name this computer. Changes nothing.",
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: changeSchema,
      },
      run: async (args) => {
        if (state === undefined) throw new Error("the project's sharing has not been read yet");
        const set = sharingSetArgument(args.set, state);
        const answer = await changeSharing(projectId, { set, apply: false });
        setApplied(null);
        setPreview({ set, answer });
        return answer;
      },
    }),
    [projectId, targets.join("|")],
  );

  useAction(
    () => ({
      descriptor: {
        key: APPLY_KEY,
        kind: ACTION_KINDS.write,
        description: `Apply a change of sharing: rewrites only Nightshift's own block of ${ignoreFile}, keeps the person's lines, stages nothing, and answers the tracked files the index now holds unexpectedly.`,
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: changeSchema,
      },
      personOnly: true,
      run: async (args) => {
        if (state === undefined) throw new Error("the project's sharing has not been read yet");
        const answer = await changeSharing(projectId, { set: sharingSetArgument(args.set, state), apply: true });
        setPreview(null);
        setDraft([]);
        setApplied(answer);
        await refresh();
        return answer;
      },
    }),
    [projectId, targets.join("|"), ignoreFile, queryClient],
  );

  useAction(
    () => ({
      descriptor: {
        key: ACCEPT_KEY,
        kind: ACTION_KINDS.write,
        description: "Accept pulled shared rules, plans or catalogs that changed since the person last accepted them, so they bind from now on.",
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: { projectId: project, paths: { type: "array", minItems: 1, items: { type: "string", enum: pulledPaths } } },
          required: ["projectId", "paths"],
          additionalProperties: false,
        },
      },
      personOnly: true,
      isAvailable: () => pulledPaths.length > 0,
      run: async (args) => {
        const answer = await acceptPulled(projectId, { paths: pathsArgument(args.paths, pulledPaths) });
        setAccepted(true);
        await refresh();
        return answer;
      },
    }),
    [projectId, pulledPaths.join("|"), queryClient],
  );

  useAction(
    () => ({
      descriptor: {
        key: CLEAN_KEY,
        kind: ACTION_KINDS.write,
        description: "Write the records named without what names this computer: its paths from the project or from ~, and each conversation by a label that still opens it for the person. Only a record the sharing or its preview lists can be named.",
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: { projectId: project, paths: { type: "array", minItems: 1, items: { type: "string" } } },
          required: ["projectId", "paths"],
          additionalProperties: false,
        },
      },
      personOnly: true,
      isAvailable: () => cleanPaths.length > 0,
      run: async (args) => {
        const answer = await cleanRecords(projectId, { paths: pathsArgument(args.paths, cleanPaths) });
        setCleaned(true);
        if (preview !== null) setPreview({ set: preview.set, answer: await changeSharing(projectId, { set: preview.set, apply: false }) });
        await refresh();
        return answer;
      },
    }),
    [projectId, cleanPaths.join("|"), preview, queryClient],
  );

  const choose = (target: string, choice: SharingSetChoice) => {
    if (state === undefined) return;
    setDraft((before) => withChoice(state, before, target, choice));
    setPreview(null);
    setApplied(null);
  };

  const namingList = (
    <>
      <NamingList naming={naming} where={where} busy={cleaning.busy !== null} onClean={(paths) => { setCleaned(false); void cleaning.click(CLEAN_KEY, { projectId, paths }); }} />
      {cleaning.error !== null && <StateView state={{ kind: "failed", message: cleaning.error }} />}
      {cleaned && (
        <Alert color="teal" variant="light" role="status" data-testid="sharing-cleaned">
          {t("sharing.naming.cleaned")}
        </Alert>
      )}
    </>
  );

  return (
    <Section title={t("sharing.title")}>
      <Stack gap="md" data-testid="sharing">
        <Text size="sm" c="dimmed">
          {t("sharing.intro")}
        </Text>
        <QueryState isPending={sharing.isPending} error={sharing.error} hasData={state !== undefined} onRetry={() => void sharing.refetch()}>
          {state !== undefined && (
            <Stack gap="md">
              {state.repository === null ? (
                <Text size="sm">{t("sharing.noRepository")}</Text>
              ) : (
                <Text size="sm" data-testid="sharing-repository">
                  {t("sharing.repository")}: <PathText path={state.repository} />
                </Text>
              )}
              {state.solo && (
                <Text size="sm" data-testid="sharing-solo">
                  {t("sharing.solo")}
                </Text>
              )}
              {state.categories.map((category) => (
                <CategoryChoice key={category.category} category={category} state={state} draft={draft} where={where} disabled={busy !== null} onChoose={choose} />
              ))}
              <Group gap="sm" wrap="wrap">
                <Text size="sm" data-testid="sharing-pending" {...(draft.length === 0 ? { c: "dimmed" } : {})}>
                  {draft.length === 0 ? t("sharing.noChange") : t("sharing.pending", { count: draft.length })}
                </Text>
                <Button variant="default" loading={busy === PREVIEW_KEY} disabled={draft.length === 0} onClick={() => void click(PREVIEW_KEY, { projectId, set: draft })}>
                  {t("sharing.preview")}
                </Button>
                <Button variant="subtle" disabled={draft.length === 0} onClick={() => { setDraft([]); setPreview(null); }}>
                  {t("sharing.discard")}
                </Button>
              </Group>
              {error !== null && <StateView state={{ kind: "failed", message: error }} />}
              {preview !== null && (
                <Part title={t("sharing.change")}>
                  <ChangeView answer={preview.answer} where={where} />
                  {namingList}
                  <Group>
                    <Button loading={busy === APPLY_KEY} onClick={() => void click(APPLY_KEY, { projectId, set: preview.set })}>
                      {t("sharing.apply")}
                    </Button>
                  </Group>
                </Part>
              )}
              {applied !== null && <AppliedView answer={applied} where={where} />}
              <SensitiveList testId="sharing-sensitive" paths={state.sensitive} where={where} />
              {preview === null && namingList}
              {state.unfollowable.length > 0 && (
                <Part title={t("sharing.unfollowable")}>
                  <Folded items={state.unfollowable}>
                  {(link) => (
                    <Row key={`${link.from} ${link.to}`} testId="sharing-unfollowable">
                      <Group gap="xs" wrap="wrap">
                        <PathText path={where(link.from)} />
                        <Text size="sm" dir="ltr">
                          →
                        </Text>
                        <PathText path={where(link.to)} />
                      </Group>
                      <Text size="sm" c="dimmed">
                        {t(`sharing.why.${link.why}`)}
                      </Text>
                    </Row>
                  )}
                  </Folded>
                </Part>
              )}
              {state.reconstructable.length > 0 && (
                <Part title={t("sharing.reconstructable")}>
                  <Folded items={state.reconstructable}>
                    {(path) => (
                      <Row key={path} testId="sharing-reconstructable">
                        <PathText path={where(path)} />
                      </Row>
                    )}
                  </Folded>
                </Part>
              )}
              {accepted && (
                <Alert color="teal" variant="light" role="status" data-testid="sharing-accepted">
                  {t("sharing.accepted")}
                </Alert>
              )}
              <PulledList pulled={state.pulled} where={where} busy={accepting.busy !== null} onAccept={(paths) => { setAccepted(false); void accepting.click(ACCEPT_KEY, { projectId, paths }); }} />
              {accepting.error !== null && <StateView state={{ kind: "failed", message: accepting.error }} />}
            </Stack>
          )}
        </QueryState>
        <RoomPanel projectId={projectId} where={where} />
      </Stack>
    </Section>
  );
};
