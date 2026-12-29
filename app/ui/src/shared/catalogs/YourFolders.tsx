import type { CatalogFolder, CatalogFoldersChange, CatalogFoldersResponse } from "@contracts/catalogs";
import { CATALOG_FOLDER_STANDINGS } from "@contracts/catalogs";
import { RULE_SETTING_PATHS } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Group, List, Skeleton, Spoiler, Stack, Text } from "@mantine/core";
import { useTranslation } from "react-i18next";
import { PathField } from "../settings/fields/PathField";
import { PathList } from "../settings/fields/PathList";
import { SaveNote } from "../settings/fields/SaveNote";
import type { Save } from "../settings/fields/field";
import { useSaving } from "../settings/fields/use-saving";
import { PROJECT_SETTINGS } from "../settings/rules";
import { QueryState } from "../ui/QueryState";
import { Section } from "../ui/Section";
import { useFailureText } from "../api/failure";
import { refusalOf, useCatalogFolders, useCommonFoldersChange } from "./api";
import { Problems } from "./Problems";
import type { CatalogPlace } from "./scopes";

const [FOLDER, FILE] = RULE_SETTING_PATHS;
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

/** How one of the two settings is saved, and what became of the last change to it. */
interface Saving {
  /** The setting's full name, as a project's rules hold it. */
  readonly setting: string;
  readonly save: Save;
  /** Takes the setting off. */
  readonly reset: () => void;
  readonly isSaving: boolean;
  readonly isSaved: boolean;
  readonly refusal: string | null;
}

type AddedProps = Readonly<{ place: CatalogPlace; added: CatalogFoldersResponse; saving: Saving }>;

/** The folder a path is picked from: a project's own paths start in its folder, and one every project reads is written in full or from `~`. */
const startOf = ({ place, added }: Pick<AddedProps, "place" | "added">): string | null => (place === null ? null : added.from);

/** The folders themselves: each is picked on the disk, and says what it brings. */
const Folders = ({ place, added, saving: { setting, save, isSaving, isSaved, refusal } }: AddedProps) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const { t: tPlans } = useTranslation(NAMESPACES.plans);
  const { folders } = added;
  return (
    <Stack gap={4}>
      <PathList
        setting={setting}
        from={startOf({ place, added })}
        label={t("own.title")}
        paths={folders.map(({ folder }) => folder)}
        path={FOLDER}
        ordered
        empty={tPlans("rules.list.noFolders")}
        disabled={isSaving}
        refusal={refusal}
        onSave={save}
        renderDetail={(path) => {
          const held = folders.find(({ folder }) => folder === path);
          return held !== undefined && <Brought folder={held} />;
        }}
      />
      <SaveNote isSaved={isSaved} refusal={refusal} />
    </Stack>
  );
};

/** The file a new entry starts from, and the way back from it. */
const Template = ({ place, added, saving: { setting, save, reset, isSaving, isSaved, refusal } }: AddedProps) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const { t: tPlans } = useTranslation(NAMESPACES.plans);
  const { template } = added;
  const isOwn = template.file !== null;
  const says = (): string => {
    if (isOwn) return t(place === null ? "own.templateSays" : "own.templateSaysProject");
    return t(place === null ? "own.templateBuiltIn" : "own.templateCommon");
  };
  return (
    <Stack gap={4}>
      <Text size="sm" fw={500}>
        {t("own.template")}
      </Text>
      <Text size="xs" c="dimmed">
        {says()}
      </Text>
      <Group gap="xs" align="flex-start">
        <PathField setting={setting} from={startOf({ place, added })} label={t("own.template")} value={template.file ?? ""} path={FILE} disabled={isSaving} refusal={refusal} onSave={save} />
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

/** What one project's own rules add, saved as its settings. */
const OfProject = ({ projectId, added }: Readonly<{ projectId: string; added: CatalogFoldersResponse }>) => {
  const [paths, template] = [added.setting ?? "", added.template.setting ?? ""];
  const folders = useSaving(projectId, PROJECT_SETTINGS, paths);
  const file = useSaving(projectId, PROJECT_SETTINGS, template);
  return (
    <>
      <Folders place={projectId} added={added} saving={{ setting: paths, ...folders }} />
      <Template place={projectId} added={added} saving={{ setting: template, ...file }} />
    </>
  );
};

/** Saves one of the person's settings for every project. */
const useCommonSaving = (catalog: string, field: keyof CatalogFoldersChange, none: CatalogFoldersChange): Saving => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const failure = useFailureText();
  const change = useCommonFoldersChange(catalog);
  const refused = change.error === null ? undefined : refusalOf(change.error)?.detail;
  const why = (): string | null => {
    if (change.error === null) return null;
    return refused === undefined ? failure(change.error) : t("refused.refused", { detail: refused });
  };
  return {
    setting: `catalogs.${catalog}.${field}`,
    save: (value, saved) => { change.mutate({ [field]: value }, { onSuccess: () => { saved?.(); } }); },
    reset: () => { change.mutate(none); },
    isSaving: change.isPending,
    isSaved: change.isSuccess,
    refusal: why(),
  };
};

/** What the person adds for every project. */
const OfEvery = ({ catalog, added }: Readonly<{ catalog: string; added: CatalogFoldersResponse }>) => {
  const folders = useCommonSaving(catalog, "paths", { paths: [] });
  const template = useCommonSaving(catalog, "template", { template: null });
  return (
    <>
      <Folders place={null} added={added} saving={folders} />
      <Template place={null} added={added} saving={template} />
    </>
  );
};

/** The folders of more entries read besides a catalog's own, and the file its new entries start from: the person's for every project, or what one project's rules name. */
export const YourFolders = ({ catalog, place }: Readonly<{ catalog: string; place: CatalogPlace }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const added = useCatalogFolders(place, catalog);
  return (
    <Section title={t(place === null ? "own.title" : "own.titleProject")}>
      <Stack gap="sm" data-testid="your-folders">
        <Text size="sm" c="dimmed">
          {t(place === null ? "own.intro" : "own.introProject")}
        </Text>
        <QueryState isPending={added.isPending} error={added.error} hasData={added.data !== undefined} onRetry={() => void added.refetch()} skeleton={<Skeleton height={LOADING_HEIGHT} radius="md" />}>
          {added.data !== undefined && (
            <Stack gap="md" key={`${place ?? ""}/${catalog}`}>
              {place === null ? <OfEvery catalog={catalog} added={added.data} /> : <OfProject projectId={place} added={added.data} />}
            </Stack>
          )}
        </QueryState>
      </Stack>
    </Section>
  );
};
