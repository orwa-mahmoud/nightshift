import type { PulledChange, SensitivePath, SharingCategoryState, SharingChangeAnswer, SharingChoice, SharingSetChoice, SharingState } from "@contracts/sharing";
import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import { FOLLOW_CATEGORY, SHARING_CHOICES } from "@contracts/sharing";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Alert, Badge, Button, Checkbox, Code, Group, NativeSelect, Stack, Text } from "@mantine/core";
import { useAction } from "@shared/catalog/context";
import { useProjects } from "@shared/projects/use-projects";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { acceptPulled, changeSharing, readSharing, useSharing } from "./api";
import { pathInProject } from "./clean";
import { Folded, Part, PathText, Row } from "./parts";
import { RoomPanel } from "./Room";
import { type SharingSetting, pathsArgument, personalPaths, sharingSetArgument, shownChoice, targetsOf, withChoice } from "./sharing-choices";
import { useClick } from "./use-click";

const READ_KEY = "sharing.read";
const PREVIEW_KEY = "sharing.preview";
const APPLY_KEY = "sharing.apply";
const ACCEPT_KEY = "sharing.accept";

const CHOICES: readonly SharingChoice[] = Object.values(SHARING_CHOICES);
/** A path may also follow its category again; a category may not. */
const PATH_CHOICES: readonly SharingSetChoice[] = [FOLLOW_CATEGORY, ...CHOICES];

/** A path as the project names it. */
type Where = (path: string) => string;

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

/** Paths that would be shared and should not be, each with what it is. */
const SensitiveList = ({ paths, where }: Readonly<{ paths: readonly SensitivePath[]; where: Where }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  if (paths.length === 0) return null;
  return (
    <Part title={t("sharing.sensitive")}>
      {paths.map((one) => (
        <Row key={one.path} testId="sharing-sensitive">
          <Group gap="xs" wrap="wrap">
            <PathText path={where(one.path)} />
            <Badge size="sm" color="red" variant="light" tt="none">
              {t(`sharing.sensitiveKinds.${one.kind}`)}
            </Badge>
          </Group>
        </Row>
      ))}
    </Part>
  );
};

/** One category's choice, then each path it covers with Git's state and its own choice. */
const CategoryChoice = ({ category, state, draft, where, onChoose }: Readonly<{ category: SharingCategoryState; state: SharingState; draft: readonly SharingSetting[]; where: Where; onChoose: (target: string, choice: SharingSetChoice) => void }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const name = t(`sharing.categories.${category.category}`);
  const label = (choice: SharingSetChoice) =>
    choice === FOLLOW_CATEGORY ? t("sharing.followsCategory", { choice: t(`sharing.choices.${category.choice}`) }) : t(`sharing.choices.${choice}`);
  const choiceSelect = (target: string, label_: string, choices: readonly SharingSetChoice[]) => (
    <NativeSelect
      size="xs"
      label={label_}
      value={shownChoice(state, draft, target) ?? ""}
      data={choices.map((choice) => ({ value: choice, label: label(choice) }))}
      onChange={(event) => {
        const chosen = choices.find((choice) => choice === event.currentTarget.value);
        if (chosen !== undefined) onChoose(target, chosen);
      }}
    />
  );
  return (
    <Row testId="sharing-category">
      {choiceSelect(category.category, t("sharing.choiceFor", { name }), CHOICES)}
      {category.paths.length === 0 ? (
        <Text size="xs" c="dimmed">
          {t("sharing.noPaths")}
        </Text>
      ) : (
        category.paths.map((path) => (
          <Group key={path.path} gap="xs" wrap="wrap" align="flex-end" data-testid="sharing-path">
            {choiceSelect(path.path, t("sharing.choiceFor", { name: where(path.path) }), PATH_CHOICES)}
            <Badge size="sm" variant="default" tt="none" dir="ltr">
              {path.key}
            </Badge>
            <Badge size="sm" variant="light" tt="none" data-testid="sharing-git">
              {t(`sharing.git.${path.git}`)}
            </Badge>
            {path.ownChoice && (
              <Badge size="sm" variant="outline" tt="none">
                {t("sharing.ownChoice")}
              </Badge>
            )}
          </Group>
        ))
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

/** What a change would do, or did: the managed block before and after, what it shares and keeps, what Git still holds. */
const ChangeView = ({ answer, where }: Readonly<{ answer: SharingChangeAnswer; where: Where }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  return (
    <Stack gap="sm" data-testid="sharing-change">
      <Group grow align="flex-start">
        <Block title={t("sharing.managedBefore")} lines={answer.managedBefore} />
        <Block title={t("sharing.managedAfter")} lines={answer.managedAfter} />
      </Group>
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
      {answer.unshareable.length > 0 && (
        <Alert color="yellow" variant="light" title={t("sharing.unshareable")} data-testid="sharing-unshareable">
          <Stack gap="xs">
            <PathList paths={answer.unshareable} where={where} testId="sharing-unshareable-path" />
            <Text size="sm">{t("sharing.unshareableNote")}</Text>
          </Stack>
        </Alert>
      )}
      <SensitiveList paths={answer.sensitive} where={where} />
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
      <SensitiveList paths={answer.sensitive} where={where} />
    </Stack>
  );
};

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
                label={t("sharing.acceptPath", { path: where(one.path) })}
                checked={picked.includes(one.path)}
                onChange={(event) => {
                  const on = event.currentTarget.checked;
                  setChosen((before) => (on ? [...before, one.path] : before.filter((path) => path !== one.path)));
                }}
              />
              <Text size="xs" c="dimmed" dir="ltr">
                {t(`sharing.categories.${one.category}`)} · {t("sharing.revision", { revision: one.revision })} · {one.accepted === null ? t("sharing.neverAccepted") : t("sharing.acceptedRevision", { revision: one.accepted })}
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
 * before it is applied, the pulled instructions waiting for acceptance, and the person's room.
 * Nothing here stages, untracks, commits, pushes or changes a remote.
 */
export const Sharing = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const queryClient = useQueryClient();
  const projects = useProjects();
  const sharing = useSharing(projectId);
  const { click, busy, error } = useClick();
  const [draft, setDraft] = useState<readonly SharingSetting[]>([]);
  const [preview, setPreview] = useState<{ set: readonly SharingSetting[]; answer: SharingChangeAnswer } | null>(null);
  const [applied, setApplied] = useState<SharingChangeAnswer | null>(null);
  const [accepted, setAccepted] = useState(false);
  const projectPath = projects.data?.projects.find((project) => project.id === projectId)?.path ?? null;
  const where: Where = (path) => pathInProject(projectPath, path);
  const state = sharing.data;
  const targets = state === undefined ? [] : targetsOf(state);
  const pulledPaths = (state?.pulled ?? []).map((one) => one.path);

  const project = { type: "string" as const, enum: [projectId], description: "The project's id." };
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
        description: "Read the project's sharing: each category and path, shared or personal, what Git holds for it, links others cannot follow, sensitive paths that would be shared, and pulled changes awaiting acceptance.",
        projectArgument: "projectId",
        arguments: { type: "object", properties: { projectId: project }, required: ["projectId"], additionalProperties: false },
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
        description: "Preview a change of sharing by category or path: Nightshift's ignore block before and after, what it newly shares or keeps personal, tracked paths Git keeps in history, and sensitive paths. Changes nothing.",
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
        description: "Apply a change of sharing: rewrites only Nightshift's own block of .nightshift/.gitignore, keeps the person's lines, stages nothing, and answers the tracked files the index now holds unexpectedly.",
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
    [projectId, targets.join("|"), queryClient],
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

  const choose = (target: string, choice: SharingSetChoice) => {
    if (state === undefined) return;
    setDraft((before) => withChoice(state, before, target, choice));
    setPreview(null);
    setApplied(null);
  };

  return (
    <Section title={t("sharing.title")}>
      <Stack gap="md" data-testid="sharing">
        <Text size="sm" c="dimmed">
          {t("sharing.intro")}
        </Text>
        {error !== null && <StateView state={{ kind: "failed", message: error }} />}
        <QueryState isPending={sharing.isPending} error={sharing.error} hasData={state !== undefined} onRetry={() => void sharing.refetch()}>
          {state !== undefined && (
            <Stack gap="md">
              {state.solo && (
                <Badge variant="light" color="teal" tt="none" data-testid="sharing-solo">
                  {t("sharing.solo")}
                </Badge>
              )}
              {state.categories.map((category) => (
                <CategoryChoice key={category.category} category={category} state={state} draft={draft} where={where} onChoose={choose} />
              ))}
              <Group gap="sm" wrap="wrap">
                {draft.length > 0 && (
                  <Text size="sm" data-testid="sharing-pending">
                    {t("sharing.pending", { count: draft.length })}
                  </Text>
                )}
                <Button variant="default" loading={busy === PREVIEW_KEY} disabled={draft.length === 0} onClick={() => void click(PREVIEW_KEY, { projectId, set: draft })}>
                  {t("sharing.preview")}
                </Button>
                <Button variant="subtle" disabled={draft.length === 0} onClick={() => { setDraft([]); setPreview(null); }}>
                  {t("sharing.discard")}
                </Button>
              </Group>
              {preview !== null && (
                <Part title={t("sharing.change")}>
                  <ChangeView answer={preview.answer} where={where} />
                  <Group>
                    <Button loading={busy === APPLY_KEY} onClick={() => void click(APPLY_KEY, { projectId, set: preview.set })}>
                      {t("sharing.apply")}
                    </Button>
                  </Group>
                </Part>
              )}
              {applied !== null && <AppliedView answer={applied} where={where} />}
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
              <SensitiveList paths={state.sensitive} where={where} />
              {accepted && (
                <Alert color="teal" variant="light" role="status" data-testid="sharing-accepted">
                  {t("sharing.accepted")}
                </Alert>
              )}
              <PulledList pulled={state.pulled} where={where} busy={busy === ACCEPT_KEY} onAccept={(paths) => { setAccepted(false); void click(ACCEPT_KEY, { projectId, paths }); }} />
            </Stack>
          )}
        </QueryState>
        <RoomPanel projectId={projectId} personal={state === undefined ? [] : personalPaths(state)} where={where} />
      </Stack>
    </Section>
  );
};
