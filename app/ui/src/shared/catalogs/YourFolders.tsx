import type { CatalogFolder, CatalogFoldersResponse } from "@contracts/catalogs";
import { CATALOG_FOLDER_STANDINGS } from "@contracts/catalogs";
import { RULE_SETTING_PATHS } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Box, Button, Group, List, Skeleton, Spoiler, Stack, Text } from "@mantine/core";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { PathField } from "../settings/fields/PathField";
import { PathList } from "../settings/fields/PathList";
import { SaveNote } from "../settings/fields/SaveNote";
import { useSaving } from "../settings/fields/use-saving";
import { PROJECT_SETTINGS } from "../settings/rules";
import { QueryState } from "../ui/QueryState";
import { Section } from "../ui/Section";
import { useCatalogFolders } from "./api";
import { Problems } from "./Problems";

const [FOLDER, FILE] = RULE_SETTING_PATHS;
const PICKER_WIDTH = 220;
const LOADING_HEIGHT = 72;
/** How much of a folder's entries shows before the rest is asked for. */
const ENTRIES_FOLD = 120;

/** What a folder brings to the catalog, or why it brings nothing. */
const Brought = ({ folder: { standing, entries, problems } }: Readonly<{ folder: CatalogFolder }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const { t: tCommon } = useTranslation();
  if (standing !== CATALOG_FOLDER_STANDINGS.readable) {
    return (
      <Text size="xs" c="red" role="alert">
        {t(`own.${standing}`)}
      </Text>
    );
  }
  return (
    <Stack gap={4}>
      <Text size="xs" c="dimmed">
        {t("count", { count: entries.length })}
      </Text>
      {entries.length > 0 && (
        <Spoiler maxHeight={ENTRIES_FOLD} showLabel={tCommon("longText.more")} hideLabel={tCommon("longText.less")}>
          <List size="xs" listStyleType="none">
            {entries.map((entry) => (
              <List.Item key={entry.key} data-testid="folder-entry">
                {entry.title}
                {entry.description !== "" && (
                  <Text span inherit c="dimmed">
                    {" · "}
                    {entry.description}
                  </Text>
                )}
              </List.Item>
            ))}
          </List>
        </Spoiler>
      )}
      <Problems problems={problems} />
    </Stack>
  );
};

type AddedProps = Readonly<{ projectId: string; added: CatalogFoldersResponse }>;

/** The folders themselves: each is picked on the disk, and says what it brings. */
const Folders = ({ projectId, added: { setting, folders } }: AddedProps) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const { t: tPlans } = useTranslation(NAMESPACES.plans);
  const { save, isSaving, isSaved, refusal } = useSaving(projectId, PROJECT_SETTINGS, setting);
  return (
    <Stack gap={4}>
      <PathList
        projectId={projectId}
        setting={setting}
        label={t("own.title")}
        paths={folders.map(({ folder }) => folder)}
        path={FOLDER}
        ordered
        empty={tPlans("rules.list.noFolders")}
        disabled={isSaving}
        refusal={refusal}
        onSave={save}
        detail={(path) => {
          const held = folders.find(({ folder }) => folder === path);
          return held !== undefined && <Brought folder={held} />;
        }}
      />
      <SaveNote isSaved={isSaved} refusal={refusal} />
    </Stack>
  );
};

/** The file a new entry of the project starts from, and the way back to the built-in one. */
const Template = ({ projectId, added: { template } }: AddedProps) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const { t: tPlans } = useTranslation(NAMESPACES.plans);
  const { save, reset, isSaving, isSaved, refusal } = useSaving(projectId, PROJECT_SETTINGS, template.setting);
  const isOwn = template.file !== null;
  return (
    <Stack gap={4}>
      <Text size="sm" fw={500}>
        {t("own.template")}
      </Text>
      <Text size="xs" c="dimmed">
        {t(isOwn ? "own.templateSays" : "own.templateBuiltIn")}
      </Text>
      <Group gap="xs" align="flex-start">
        <PathField projectId={projectId} setting={template.setting} label={t("own.template")} value={template.file ?? ""} path={FILE} disabled={isSaving} refusal={refusal} onSave={save} />
        {isOwn && (
          <Button size="compact-xs" variant="subtle" disabled={isSaving} onClick={reset}>
            {tPlans("rules.useDefault")}
          </Button>
        )}
      </Group>
      {isOwn && !template.found && (
        <Text size="xs" c="red" role="alert">
          {t("own.templateMissing")}
        </Text>
      )}
      <SaveNote isSaved={isSaved} refusal={refusal} />
    </Stack>
  );
};

const OfProject = ({ projectId, catalog }: Readonly<{ projectId: string; catalog: string }>) => {
  const added = useCatalogFolders(projectId, catalog);
  return (
    <QueryState isPending={added.isPending} error={added.error} hasData={added.data !== undefined} onRetry={() => void added.refetch()} skeleton={<Skeleton height={LOADING_HEIGHT} radius="md" />}>
      {added.data !== undefined && (
        <Stack gap="md">
          <Folders projectId={projectId} added={added.data} />
          <Template projectId={projectId} added={added.data} />
        </Stack>
      )}
    </QueryState>
  );
};

interface Props {
  readonly catalog: string;
  /** The project whose folders these are; null while there is none. */
  readonly projectId: string | null;
  /** What picks the project. */
  readonly project: ReactNode;
}

/** The folders of a person's own entries that a project reads besides a catalog's shared ones, and the file its new entries start from. */
export const YourFolders = ({ catalog, projectId, project }: Props) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  return (
    <Section title={t("own.title")}>
      <Stack gap="sm" data-testid="your-folders">
        <Group justify="space-between" align="flex-start" gap="md">
          <Text size="sm" c="dimmed" style={{ flex: "1 1 280px" }}>
            {t("own.intro")}
          </Text>
          <Box w={PICKER_WIDTH}>{project}</Box>
        </Group>
        {projectId !== null && <OfProject key={`${projectId}/${catalog}`} projectId={projectId} catalog={catalog} />}
      </Stack>
    </Section>
  );
};
