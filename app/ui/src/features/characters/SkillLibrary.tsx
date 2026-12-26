import { type SkillsResponse, type SkillSummary, SKILL_SOURCE_KINDS } from "@contracts/skills";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack, Text } from "@mantine/core";
import { Dialog } from "@shared/ui/Dialog";
import { FindField, isFound } from "@shared/ui/FindField";
import { useSkills } from "@shared/skills/api";
import { ImportSkillDialog } from "@shared/skills/ImportSkillDialog";
import { PageAction } from "@shared/ui/PageActions";
import { PathText } from "@shared/ui/PathText";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { useUnsaved } from "@shared/ui/use-unsaved";
import { IconDownload, IconPlus } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useSourceName } from "@shared/skills/choices";
import { type SkillEditing, SkillForm } from "./SkillForm";
import { useSkillActions } from "./use-skill-actions";
import { SkillSources } from "./SkillSources";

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
  const skills = useSkills();
  const [editing, setEditing] = useState<SkillEditing | null>(null);
  const [importing, setImporting] = useState(false);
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
            <PageAction label={t("skills.import.title")} icon={<IconDownload size={16} />} onClick={() => { setImporting(true); }} />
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
            <SkillSources sources={listing.sources} />
          </Stack>
        )}
      </QueryState>
      <ImportSkillDialog opened={importing} onClose={() => { setImporting(false); }} />
      <Dialog opened={editing !== null} onClose={close} title={editing === null ? "" : titleOf(editing)} size="lg">
        {editing !== null && <SkillForm editing={editing} taken={listing?.skills ?? []} onOpen={(skill) => { setEditing({ kind: "open", skill }); }} onTyped={setTyped} onDone={done} onCancel={close} />}
      </Dialog>
      {question}
    </Section>
  );
};
