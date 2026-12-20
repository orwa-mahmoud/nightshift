import type { ProjectHistory } from "@contracts/history";
import { NAMESPACES } from "@core/constants";
import { Accordion, Stack, Text } from "@mantine/core";
import { Blocks } from "@shared/markdown/Blocks";
import { parseBlocks } from "@shared/markdown/parse";
import { recordLinks } from "@shared/records/paths";
import { SummaryCards } from "@shared/records/SummaryCards";
import { Section } from "@shared/ui/Section";
import { useTranslation } from "react-i18next";

/** The subject files stand beside the index, in a folder of their own. */
const subjectFile = (indexPath: string, name: string): string => `${indexPath.slice(0, indexPath.lastIndexOf("/"))}/history/${name}.md`;

/** What the project's condensed history holds in force, subject by subject, each with the file that keeps its details. Nothing for a history nobody condensed. */
export const CondensedSubjects = ({ projectId, history }: Readonly<{ projectId: string; history: ProjectHistory }>) => {
  const { t } = useTranslation(NAMESPACES.history);
  const { condensed, subjects, indexPath } = history;
  if (condensed === null && subjects.length === 0) return null;
  return (
    <Section title={t("subjects.title")}>
      <Stack gap="md" data-testid="condensed-subjects">
        <Text size="sm" c="dimmed">
          {t("subjects.about")}
        </Text>
        {condensed !== null && <SummaryCards markdown={condensed} context={recordLinks(projectId, indexPath)} />}
        {subjects.length > 0 && (
          <Accordion variant="contained" multiple>
            {subjects.map(({ name, text }) => (
              <Accordion.Item key={name} value={name}>
                <Accordion.Control>
                  <Text size="sm">{t("subjects.details", { name: name.replaceAll("-", " ") })}</Text>
                </Accordion.Control>
                <Accordion.Panel>
                  <Blocks blocks={parseBlocks(text)} context={recordLinks(projectId, indexPath === null ? null : subjectFile(indexPath, name))} />
                </Accordion.Panel>
              </Accordion.Item>
            ))}
          </Accordion>
        )}
      </Stack>
    </Section>
  );
};
