import type { SkillSource, SkillsResponse, SkillSummary } from "@contracts/skills";
import { SKILL_SOURCE_KINDS, SKILL_SOURCE_STATES } from "@contracts/skills";
import { NAMESPACES } from "@core/constants";
import { Badge, Box, Button, Group, Stack, Text, TextInput } from "@mantine/core";
import { FolderDialog } from "@shared/folders/FolderDialog";
import { ConfirmButton } from "@shared/ui/ConfirmButton";
import { Dialog } from "@shared/ui/Dialog";
import { FindField, isFound } from "@shared/ui/FindField";
import { addSkillLibrary, refreshSkills, removeSkillLibrary, useSkills } from "@shared/skills/api";
import { PageAction } from "@shared/ui/PageActions";
import { PathText } from "@shared/ui/PathText";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { useUnsaved } from "@shared/ui/use-unsaved";
import { IconPlus } from "@tabler/icons-react";
import { useQueryClient } from "@tanstack/react-query";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { useSourceName } from "@shared/skills/choices";
import { type SkillEditing, SkillForm } from "./SkillForm";
import { useCall } from "./use-call";
import { useSkillActions } from "./use-skill-actions";

/** A path from the root of the disk, as macOS, Linux or Windows writes one, or from the person's home. */
const FULL_PATH = /^(\/|~(?:\/|$)|[A-Za-z]:[\\/]|\\\\)/;

const STATE_COLORS = { [SKILL_SOURCE_STATES.ready]: "teal", [SKILL_SOURCE_STATES.missing]: "orange", [SKILL_SOURCE_STATES.unreadable]: "red" } as const;

/** One source: its name, its folder, whether it could be read, and for a library, forgetting it. */
const SourceRow = ({ source, onForget, busy }: Readonly<{ source: SkillSource; onForget: () => void; busy: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.characters);
  const sourceName = useSourceName();
  const name = sourceName(source);
  return (
    <Group justify="space-between" wrap="nowrap" align="flex-start" data-testid="skill-source" data-source={source.id} data-state={source.state}>
      <Stack gap={0} style={{ minInlineSize: 0 }}>
        <Group gap={6} wrap="nowrap">
          <Text size="sm" fw={600} truncate>
            {name}
          </Text>
          <Badge color={STATE_COLORS[source.state]} variant="light">
            {t(`skills.states.${source.state}`)}
          </Badge>
        </Group>
        {source.kind === SKILL_SOURCE_KINDS.library && <PathText path={source.path} size="xs" c="dimmed" />}
        {source.state !== SKILL_SOURCE_STATES.ready && (
          <Text size="xs" c="orange">
            {t(`skills.stateHints.${source.state}`)}
          </Text>
        )}
        {source.state === SKILL_SOURCE_STATES.unreadable && source.problem !== null && (
          <Text size="xs" c="dimmed" dir="ltr">
            {source.problem}
          </Text>
        )}
      </Stack>
      {source.kind === SKILL_SOURCE_KINDS.library && (
        <ConfirmButton size="compact-xs" variant="subtle" loading={busy} label={t("skills.forget")} aria-label={t("skills.forgetOf", { name })} body={t("skills.forgetBody")} onConfirm={onForget} />
      )}
    </Group>
  );
};

/** Draws a field's input with something beside it, in one row under the field's label. */
const withBeside = (beside: ReactNode) => (input: ReactNode): ReactNode => (
  <Group gap="xs" wrap="nowrap">
    <Box flex={1}>{input}</Box>
    {beside}
  </Group>
);

/** A local folder of skill packages, added as a library by the name the person gives it. */
const AddLibrary = ({ sources }: Readonly<{ sources: readonly SkillSource[] }>) => {
  const { t } = useTranslation(NAMESPACES.characters);
  const { t: tPlans } = useTranslation(NAMESPACES.plans);
  const queryClient = useQueryClient();
  const call = useCall("skill.library.add");
  const [name, setName] = useState("");
  const [path, setPath] = useState("");
  const [tried, setTried] = useState(false);
  const [picking, setPicking] = useState(false);
  const wanted = name.trim().toLowerCase();
  const nameProblem = (): string | undefined => {
    if (wanted === "") return tried ? t("skills.libraryNameNeeded") : undefined;
    return sources.some((source) => source.kind === SKILL_SOURCE_KINDS.library && source.name.toLowerCase() === wanted) ? t("skills.libraryNameTaken") : undefined;
  };
  const wrongName = nameProblem();
  const wrongPath = !FULL_PATH.test(path.trim());
  const add = () => {
    setTried(true);
    if (wanted === "" || wrongName !== undefined || wrongPath || call.pending) return;
    void call.run(async () => {
      await refreshSkills(queryClient, await addSkillLibrary({ name: name.trim(), path: path.trim() }));
      setName("");
      setPath("");
      setTried(false);
    });
  };
  return (
    <form onSubmit={(event) => { event.preventDefault(); add(); }} noValidate data-testid="add-skill-library">
      <Stack gap={4}>
        <Group gap="xs" align="flex-start" wrap="wrap">
          <TextInput label={t("skills.libraryName")} value={name} onChange={(event) => { setName(event.currentTarget.value); }} readOnly={call.pending} error={wrongName} required dir="auto" style={{ flex: "1 1 10rem" }} />
          <TextInput
            label={t("skills.libraryPath")}
            value={path}
            onChange={(event) => { setPath(event.currentTarget.value); }}
            readOnly={call.pending}
            error={tried && wrongPath ? t("skills.libraryPathNeeded") : undefined}
            required
            dir="ltr"
            style={{ flex: "2 1 16rem" }}
            inputContainer={withBeside(
              <Button variant="light" style={{ flex: "none" }} aria-label={tPlans("rules.list.pickPath", { name: t("skills.libraryPath") })} onClick={() => { setPicking(true); }}>
                {tPlans("rules.list.choosePath.folder")}
              </Button>,
            )}
          />
        </Group>
        <Text size="xs" c="dimmed">
          {t("skills.libraryHint")}
        </Text>
        <Button type="submit" size="xs" loading={call.pending} style={{ alignSelf: "flex-start" }}>
          {t("skills.addLibrary")}
        </Button>
        {call.error !== null && <StateView state={{ kind: "failed", message: call.error }} />}
      </Stack>
      <FolderDialog opened={picking} title={t("skills.addLibrary")} error={null} onClose={() => { setPicking(false); }} onPick={(picked) => { setPath(picked); setPicking(false); }} />
    </form>
  );
};

const SkillListRow = ({ skill, listing, onOpen }: Readonly<{ skill: SkillSummary; listing: SkillsResponse; onOpen: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.characters);
  const sourceName = useSourceName();
  const source = listing.sources.find((candidate) => candidate.id === skill.source);
  const own = source?.kind === SKILL_SOURCE_KINDS.personal;
  return (
    <Group justify="space-between" wrap="nowrap" align="flex-start" data-testid="skill" data-source={skill.source} data-key={skill.key}>
      <Stack gap={0} style={{ minInlineSize: 0 }}>
        <Group gap={6} wrap="nowrap">
          <Text size="sm" fw={600} dir="ltr">
            {skill.key}
          </Text>
          <Text size="xs" c="dimmed" truncate>
            {sourceName(source)}
          </Text>
        </Group>
        <Text size="xs" lineClamp={2} dir="auto">
          {skill.description}
        </Text>
        {skill.origin !== null && (
          <Text size="xs" c="dimmed">
            {t("skills.copiedFrom", { key: skill.origin.key, source: skill.origin.sourceName === "" ? t("skills.yourOwn") : skill.origin.sourceName })}
          </Text>
        )}
      </Stack>
      <Button size="compact-xs" variant="light" aria-label={t(own ? "skills.changeOf" : "skills.readOf", { key: skill.key })} onClick={onOpen}>
        {t(own ? "skills.change" : "skills.read")}
      </Button>
    </Group>
  );
};

/** What the person's skills are made of: their own, each library they added, and what a library holds that cannot be offered. */
export const SkillLibrary = () => {
  const { t } = useTranslation(NAMESPACES.characters);
  const { t: tCommon } = useTranslation();
  const queryClient = useQueryClient();
  const skills = useSkills();
  const forget = useCall("skill.library.remove");
  const [forgetting, setForgetting] = useState<string | null>(null);
  const [editing, setEditing] = useState<SkillEditing | null>(null);
  const { setTyped, done, close, question } = useUnsaved(() => { setEditing(null); });
  const [sought, setSought] = useState("");
  const listing = skills.data;
  const shown = (listing?.skills ?? []).filter((skill) => isFound(sought, [skill.key, skill.description]));
  useSkillActions(listing);
  const titleOf = (open: SkillEditing) => (open.kind === "new" ? t("skills.new") : open.skill.key);
  return (
    <Section title={t("skills.title")}>
      <QueryState isPending={skills.isPending} error={skills.error} hasData={listing !== undefined} onRetry={() => void skills.refetch()}>
        {listing !== undefined && (
          <Stack gap="md" data-testid="skill-library">
            <Text size="xs" c="dimmed">
              {t("skills.intro")}
            </Text>
            <PageAction label={t("skills.new")} icon={<IconPlus size={16} />} onClick={() => { setEditing({ kind: "new" }); }} />
            <Stack gap={6}>
              <Text size="sm" fw={500}>
                {t("skills.listLabel")}
              </Text>
              {listing.skills.length === 0 && (
                <Text size="xs" c="dimmed">
                  {t("skills.empty")}
                </Text>
              )}
              <FindField label={t("skills.search")} count={listing.skills.length} value={sought} onChange={setSought} />
              {listing.skills.length > 0 && shown.length === 0 && (
                <Text size="xs" c="dimmed">
                  {tCommon("states.noMatch")}
                </Text>
              )}
              {shown.map((skill) => (
                <SkillListRow key={`${skill.source}/${skill.key}`} skill={skill} listing={listing} onOpen={() => { setEditing({ kind: "open", skill }); }} />
              ))}
            </Stack>
            {listing.problems.length > 0 && (
              <Stack gap={4} data-testid="skill-problems">
                <Text size="sm" fw={500}>
                  {t("skills.problems")}
                </Text>
                {listing.problems.map((problem) => (
                  <Stack key={`${problem.source}/${problem.folder}`} gap={0} data-testid="skill-problem">
                    <PathText path={problem.folder} size="xs" c="dimmed" />
                    <Text size="xs" c="orange" dir="ltr">
                      {problem.problem}
                    </Text>
                  </Stack>
                ))}
              </Stack>
            )}
            <Stack gap={6}>
              <Text size="sm" fw={500}>
                {t("skills.sources")}
              </Text>
              {listing.sources.map((source) => (
                <SourceRow
                  key={source.id}
                  source={source}
                  busy={forget.pending && forgetting === source.id}
                  onForget={() => {
                    setForgetting(source.id);
                    void forget.run(async () => { await refreshSkills(queryClient, await removeSkillLibrary(source.id)); });
                  }}
                />
              ))}
              {forget.error !== null && <StateView state={{ kind: "failed", message: forget.error }} />}
              <AddLibrary sources={listing.sources} />
            </Stack>
          </Stack>
        )}
      </QueryState>
      <Dialog opened={editing !== null} onClose={close} title={editing === null ? "" : titleOf(editing)} size="lg">
        {editing !== null && <SkillForm editing={editing} taken={listing?.skills ?? []} onOpen={(skill) => { setEditing({ kind: "open", skill }); }} onTyped={setTyped} onDone={done} onCancel={close} />}
      </Dialog>
      {question}
    </Section>
  );
};
