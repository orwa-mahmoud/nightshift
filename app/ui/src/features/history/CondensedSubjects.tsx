import type { ProjectHistory } from "@contracts/history";
import { NAMESPACES } from "@core/constants";
import { folderOf } from "@core/path-names";
import { Accordion, Stack, Text } from "@mantine/core";
import { Blocks } from "@shared/markdown/Blocks";
import { InlineText } from "@shared/markdown/InlineText";
import { parseBlocks } from "@shared/markdown/parse";
import { recordLinks } from "@shared/records/paths";
import { Fact } from "@shared/records/RecordPart";
import { Section } from "@shared/ui/Section";
import { useTranslation } from "react-i18next";
import { type Subject, SUBJECT_FIELDS, subjectsOf } from "./condensed";

/** The subject files stand beside the index, in a folder of their own. */
const subjectFile = (indexPath: string, name: string): string => `${folderOf(indexPath)}/history/${name}.md`;

const SubjectBody = ({ projectId, indexPath, subject }: Readonly<{ projectId: string; indexPath: string | null; subject: Subject }>) => {
  const { t } = useTranslation(NAMESPACES.history);
  const links = recordLinks(projectId, indexPath);
  const { fields, rest, details, name } = subject;
  return (
    <Stack gap="sm">
      {SUBJECT_FIELDS.flatMap((field) => {
        const text = fields.get(field);
        return text === undefined || text === "" ? [] : [<Fact key={field} label={t(`subjects.fields.${field}`)}><Blocks blocks={parseBlocks(text)} context={links} /></Fact>];
      })}
      {rest !== "" && <Blocks blocks={parseBlocks(rest)} context={links} />}
      {details !== null && (
        <Fact label={t("subjects.details")}>
          <Blocks blocks={parseBlocks(details)} context={recordLinks(projectId, indexPath === null ? null : subjectFile(indexPath, name.replaceAll(" ", "-")))} />
        </Fact>
      )}
    </Stack>
  );
};

/** What the project's condensed history holds in force, subject by subject; each opens to its reason, what it replaced and its details. Nothing for a history nobody condensed. */
export const CondensedSubjects = ({ projectId, history }: Readonly<{ projectId: string; history: ProjectHistory }>) => {
  const { t } = useTranslation(NAMESPACES.history);
  const { condensed, indexPath } = history;
  const { lead, subjects } = subjectsOf(condensed, history.subjects);
  if (lead === "" && subjects.length === 0) return null;
  return (
    <Section title={t("subjects.title")}>
      <Stack gap="md" data-testid="condensed-subjects">
        <Text size="sm" c="dimmed">
          {t("subjects.about")}
        </Text>
        {lead !== "" && <Blocks blocks={parseBlocks(lead)} context={recordLinks(projectId, indexPath)} />}
        {subjects.length > 0 && (
          <Accordion variant="contained" multiple>
            {subjects.map((subject) => (
              <Accordion.Item key={subject.name} value={subject.name}>
                <Accordion.Control>
                  <Text size="sm" fw={500}><InlineText text={subject.name} /></Text>
                  <Text size="sm" c="dimmed" lineClamp={2}>
                    <InlineText text={subject.fields.get("Now") ?? ""} />
                  </Text>
                </Accordion.Control>
                <Accordion.Panel>
                  <SubjectBody projectId={projectId} indexPath={indexPath} subject={subject} />
                </Accordion.Panel>
              </Accordion.Item>
            ))}
          </Accordion>
        )}
      </Stack>
    </Section>
  );
};
