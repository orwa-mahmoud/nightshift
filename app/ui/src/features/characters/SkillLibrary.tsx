import type { SkillSource, SkillsResponse, SkillSummary } from "@contracts/skills";
import { SKILL_SOURCE_KINDS, SKILL_SOURCE_STATES } from "@contracts/skills";
import { NAMESPACES } from "@core/constants";
import { Badge, Button, Group, Stack, Text, TextInput } from "@mantine/core";
import { Dialog } from "@shared/ui/Dialog";
import { addSkillLibrary, refreshSkills, removeSkillLibrary, useSkills } from "@shared/skills/api";
import { PathText } from "@shared/ui/PathText";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { IconPlus } from "@tabler/icons-react";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useSourceName } from "@shared/skills/choices";
import { type SkillEditing, SkillForm } from "./SkillForm";
import { useCall } from "./use-call";
import { useSkillActions } from "./use-skill-actions";

const STATE_COLORS = { [SKILL_SOURCE_STATES.ready]: "teal", [SKILL_SOURCE_STATES.missing]: "orange", [SKILL_SOURCE_STATES.unreadable]: "red" } as const;

/** One source: its name, its folder, whether it could be read, and for a library, forgetting it. */
const SourceRow = ({ source, onForget, busy }: Readonly<{ source: SkillSource; onForget: () => void; busy: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.characters);
  const sourceName = useSourceName();
  const name = sourceName(source, source.id);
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
        {source.problem !== null && (
          <Text size="xs" c="orange" dir="ltr">
            {source.problem}
          </Text>
        )}
      </Stack>
      {source.kind === SKILL_SOURCE_KINDS.library && (
        <Button size="compact-xs" variant="subtle" color="red" loading={busy} aria-label={t("skills.forgetOf", { name })} onClick={onForget}>
          {t("skills.forget")}
        </Button>
      )}
    </Group>
  );
};

/** A local folder of skill packages, added as a library by the name the person gives it. */
const AddLibrary = () => {
  const { t } = useTranslation(NAMESPACES.characters);
  const queryClient = useQueryClient();
  const call = useCall("skill.library.add");
  const [name, setName] = useState("");
  const [path, setPath] = useState("");
  const add = () => {
    void call.run(async () => {
      await refreshSkills(queryClient, await addSkillLibrary({ name: name.trim(), path: path.trim() }));
      setName("");
      setPath("");
    });
  };
  return (
    <Stack gap={4} data-testid="add-skill-library">
      <Group gap="xs" align="flex-end" wrap="wrap">
        <TextInput label={t("skills.libraryName")} value={name} onChange={(event) => { setName(event.currentTarget.value); }} style={{ flex: "1 1 10rem" }} />
        <TextInput label={t("skills.libraryPath")} value={path} onChange={(event) => { setPath(event.currentTarget.value); }} dir="ltr" style={{ flex: "2 1 16rem" }} />
        <Button onClick={add} loading={call.pending} disabled={name.trim() === "" || path.trim() === ""}>
          {t("skills.addLibrary")}
        </Button>
      </Group>
      <Text size="xs" c="dimmed">
        {t("skills.libraryHint")}
      </Text>
      {call.error !== null && <StateView state={{ kind: "failed", message: call.error }} />}
    </Stack>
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
            {sourceName(source, skill.source)}
          </Text>
        </Group>
        <Text size="xs" lineClamp={2}>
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
  const queryClient = useQueryClient();
  const skills = useSkills();
  const forget = useCall("skill.library.remove");
  const [forgetting, setForgetting] = useState<string | null>(null);
  const [editing, setEditing] = useState<SkillEditing | null>(null);
  const listing = skills.data;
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
            <Button size="xs" variant="light" leftSection={<IconPlus size={14} />} style={{ alignSelf: "flex-start" }} onClick={() => { setEditing({ kind: "new" }); }}>
              {t("skills.new")}
            </Button>
            <Stack gap={6}>
              <Text size="sm" fw={500}>
                {t("skills.listLabel")}
              </Text>
              {listing.skills.length === 0 && (
                <Text size="xs" c="dimmed">
                  {t("skills.empty")}
                </Text>
              )}
              {listing.skills.map((skill) => (
                <SkillListRow key={`${skill.source}/${skill.key}`} skill={skill} listing={listing} onOpen={() => { setEditing({ kind: "open", skill }); }} />
              ))}
            </Stack>
            {listing.problems.length > 0 && (
              <Stack gap={4} data-testid="skill-problems">
                <Text size="sm" fw={500}>
                  {t("skills.problems")}
                </Text>
                {listing.problems.map((problem) => (
                  <Text key={`${problem.source}/${problem.folder}`} size="xs" c="orange" dir="ltr" data-testid="skill-problem">
                    {problem.problem}
                  </Text>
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
              <AddLibrary />
            </Stack>
          </Stack>
        )}
      </QueryState>
      <Dialog opened={editing !== null} onClose={() => { setEditing(null); }} title={editing === null ? "" : titleOf(editing)} size="lg">
        {editing !== null && <SkillForm editing={editing} taken={listing?.skills ?? []} onOpen={(skill) => { setEditing({ kind: "open", skill }); }} onClose={() => { setEditing(null); }} />}
      </Dialog>
    </Section>
  );
};
