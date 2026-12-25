import { CATALOG_ACTIONS, CATALOG_SCOPES, PERMISSION_WORDS, PROFILE_PERMISSIONS, PROFILE_PICKS, type Catalog, type CatalogEntry, type PermissionWord, type ProfileUse } from "@contracts/catalogs";
import { NAMESPACES } from "@core/constants";
import { REMOVES } from "@core/theme";
import { ActionIcon, Badge, Checkbox, Group, Menu, Paper, SegmentedControl, Select, SimpleGrid, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import type { FactOption } from "@shared/catalogs/EntryForm";
import { hidingKey, hidingStep } from "@shared/catalogs/hiding";
import { Refusal } from "@shared/catalogs/Refusal";
import { scopeOf } from "@shared/catalogs/scopes";
import { SourceBadge } from "@shared/catalogs/SourceBadge";
import { InlineText } from "@shared/markdown/InlineText";
import { ConfirmDialog } from "@shared/ui/ConfirmButton";
import { IconCopy, IconDots, IconEye, IconEyeOff, IconPencil, IconTrash } from "@tabler/icons-react";
import { useCallback, useState } from "react";
import { useTranslation } from "react-i18next";
import { NoProjects } from "../NoProjects";
import { changeProfiles, chooseFor, deleteProfile, saveProfile, useProfileChange, usesProfile } from "./api";
import classes from "./profiles.module.css";

const ICON = 14;

const factOf = (entry: CatalogEntry, name: string): string => entry.facts.find((fact) => fact.name === name)?.value ?? "";

const isPermissionWord = (value: string): value is PermissionWord => (Object.values(PERMISSION_WORDS) as readonly string[]).includes(value);

/** What a profile can pick for one of its facts: the entries of that fact's catalog, by title; null for a fact that picks none. */
export const pickOptions = (catalogs: readonly Catalog[], fact: string): readonly FactOption[] | null => {
  const pick = PROFILE_PICKS.find((each) => each.fact === fact);
  if (pick === undefined) return null;
  return (catalogs.find((catalog) => catalog.name === pick.catalog)?.entries ?? []).map((entry) => ({ value: entry.key, label: entry.title }));
};

/** What deleting a profile leaves, and the projects it is taken from. */
export const DeletionNote = ({ entry, users }: Readonly<{ entry: CatalogEntry; users: readonly ProfileUse[] }>) => {
  const { t } = useTranslation(NAMESPACES.settings);
  const format = useFormat();
  const replaces = entry.replaced.length > 0;
  return (
    <Stack gap="xs">
      <span>{t(replaces ? "profiles.deleteReplaced" : "profiles.deleteBody")}</span>
      {!replaces && users.length > 0 && <span>{t("profiles.deleteUsed", { projects: format.names(users.map((project) => project.name)) })}</span>}
    </Stack>
  );
};

interface Props {
  readonly entry: CatalogEntry;
  /** The catalog of profiles. */
  readonly catalog: Catalog;
  readonly catalogs: readonly Catalog[];
  readonly projects: readonly ProfileUse[];
  /** The address names this profile, so the page goes to it. */
  readonly asked: boolean;
  readonly onEdit: () => void;
  readonly onCopy: () => void;
}

type MenuProps = Pick<Props, "entry" | "catalog" | "projects" | "onEdit" | "onCopy"> & {
  readonly busy: boolean;
  readonly onChange: (run: () => Promise<unknown>) => void;
};

/** What a person can do with a profile besides choosing its parts. One that ships with Nightshift cannot be deleted. */
const ProfileMenu = ({ entry, catalog, projects, busy, onChange, onEdit, onCopy }: Readonly<MenuProps>) => {
  const { t } = useTranslation(NAMESPACES.settings);
  const { t: tCatalogs } = useTranslation(NAMESPACES.catalogs);
  const [deleting, setDeleting] = useState(false);
  const hidden = entry.hiddenFor.includes(CATALOG_SCOPES.person);
  const hiding = hidingKey(catalog, entry.key, CATALOG_SCOPES.person);
  const users = projects.filter((project) => usesProfile(project, entry.key));
  return (
    <>
      <Menu position="bottom-end" withinPortal>
        <Menu.Target>
          <ActionIcon variant="default" aria-label={tCatalogs("entry.more", { title: entry.title })} disabled={busy}>
            <IconDots size={16} />
          </ActionIcon>
        </Menu.Target>
        <Menu.Dropdown>
          <Menu.Item leftSection={<IconPencil size={ICON} />} onClick={onEdit}>
            {t("profiles.edit")}
          </Menu.Item>
          <Menu.Item leftSection={<IconCopy size={ICON} />} onClick={onCopy}>
            {t("profiles.copy")}
          </Menu.Item>
          <Menu.Item leftSection={hidden ? <IconEye size={ICON} /> : <IconEyeOff size={ICON} />} onClick={() => { onChange(() => changeProfiles(hidden ? { action: CATALOG_ACTIONS.show, key: hiding } : { action: CATALOG_ACTIONS.hide, key: entry.key })); }}>
            {tCatalogs(`entry.${hidingStep(hidden, hiding, entry.key)}`)}
          </Menu.Item>
          {scopeOf(entry.source) !== null && (
            <Menu.Item color={REMOVES} leftSection={<IconTrash size={ICON} />} onClick={() => { setDeleting(true); }}>
              {tCatalogs("entry.delete")}
            </Menu.Item>
          )}
        </Menu.Dropdown>
      </Menu>
      <ConfirmDialog
        opened={deleting}
        title={tCatalogs("dialog.deleteEntry", { title: entry.title })}
        body={<DeletionNote entry={entry} users={users} />}
        action={tCatalogs("entry.delete")}
        onClose={() => { setDeleting(false); }}
        onConfirm={() => { onChange(() => deleteProfile(entry, users)); }}
      />
    </>
  );
};

/** One profile: its parts, its permissions and the projects that use it. The parts of one that ships with Nightshift are read, and a copy can change them. */
export const ProfileCard = ({ entry, catalog, catalogs, projects, asked, onEdit, onCopy }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.settings);
  const { t: tCatalogs } = useTranslation(NAMESPACES.catalogs);
  const format = useFormat();
  const change = useProfileChange();
  const busy = change.isPending;
  const onChange = (run: () => Promise<unknown>) => { change.mutate(run); };
  const own = scopeOf(entry.source) !== null;
  const goTo = useCallback((card: HTMLElement | null) => { if (asked) card?.scrollIntoView({ block: "start" }); }, [asked]);
  const save = (fact: string, value: string) => {
    onChange(() => saveProfile(entry.key, entry.title, entry.description, { [fact]: value }));
  };
  const picks = PROFILE_PICKS.map(({ fact }) => {
    const options = pickOptions(catalogs, fact) ?? [];
    const key = factOf(entry, fact);
    const title = options.find((option) => option.value === key)?.label;
    return { fact, options, key, title, missing: title === undefined && key !== "" ? t("profiles.missing", { name: key }) : undefined };
  });
  /** The permissions it settles itself; every other one is the project's to say. */
  const decided = PROFILE_PERMISSIONS.flatMap((category) => {
    const word = factOf(entry, category);
    return isPermissionWord(word) && word !== PERMISSION_WORDS.project ? [{ category, word }] : [];
  });
  return (
    <Paper ref={goTo} withBorder p="md" radius="md" className={classes.card} data-testid={`profile-${entry.key}`} data-asked={asked} data-hidden={entry.hiddenFor.length > 0}>
      <Stack gap="sm">
        <Group justify="space-between" wrap="nowrap" align="flex-start">
          <Stack gap={0} miw={0}>
            <Group gap="xs">
              <Text fw={600} dir="auto">
                {entry.title}
              </Text>
              <SourceBadge entry={entry} />
              {entry.hiddenFor.map((scope) => (
                <Badge key={scope} size="xs" variant="outline" color="orange">
                  {tCatalogs(`hiddenFor.${scope}`)}
                </Badge>
              ))}
            </Group>
            {entry.description !== "" && (
              <Text size="sm" c="dimmed" dir="auto">
                <InlineText text={entry.description} />
              </Text>
            )}
          </Stack>
          <ProfileMenu entry={entry} catalog={catalog} projects={projects} busy={busy} onChange={onChange} onEdit={onEdit} onCopy={onCopy} />
        </Group>
        {own ? (
          <>
            <SimpleGrid cols={{ base: 1, sm: 2 }} spacing="sm">
              {picks.map((pick) => (
                <Select
                  key={pick.fact}
                  label={tCatalogs(`facts.${pick.fact}`)}
                  data={pick.options}
                  value={pick.title === undefined ? null : pick.key}
                  error={pick.missing}
                  onChange={(value) => { if (value !== null) save(pick.fact, value); }}
                  disabled={busy}
                  allowDeselect={false}
                />
              ))}
            </SimpleGrid>
            <Text size="sm" fw={600}>
              {t("profiles.permissions")}
            </Text>
            {PROFILE_PERMISSIONS.map((category) => {
              const said = factOf(entry, category);
              return (
                <Group key={category} justify="space-between" wrap="wrap" gap="xs">
                  <Text size="sm">{tCatalogs(`facts.${category}`)}</Text>
                  <SegmentedControl
                    size="xs"
                    classNames={{ root: classes.words, label: classes.word }}
                    disabled={busy}
                    value={isPermissionWord(said) ? said : PERMISSION_WORDS.project}
                    onChange={(value) => { save(category, value); }}
                    data={Object.values(PERMISSION_WORDS).map((word) => ({ value: word, label: tCatalogs(`factValues.${word}`) }))}
                  />
                </Group>
              );
            })}
          </>
        ) : (
          <Stack gap={4}>
            {picks.map((pick) => (
              <Text key={pick.fact} size="sm">
                <Text span inherit c="dimmed">
                  {tCatalogs(`facts.${pick.fact}`)}:
                </Text>{" "}
                {pick.title ?? pick.missing}
              </Text>
            ))}
            <Text size="sm">
              <Text span inherit c="dimmed">
                {t("profiles.permissions")}:
              </Text>{" "}
              {decided.length === 0 ? t("profiles.permissionsOfProject") : format.names(decided.map(({ category, word }) => [tCatalogs(`facts.${category}`), tCatalogs(`factValues.${word}`)].join(" · ")))}
            </Text>
          </Stack>
        )}
        <Text size="sm" fw={600}>
          {t("profiles.projects")}
        </Text>
        {projects.length === 0 ? (
          <NoProjects />
        ) : (
          <Group gap="md" align="flex-start">
            {projects.map((project) => (
              <Checkbox
                key={project.id}
                label={project.name}
                {...(project.own.includes(entry.key) ? { description: t("profiles.ownHolds") } : {})}
                checked={usesProfile(project, entry.key)}
                disabled={busy || project.own.includes(entry.key)}
                onChange={(event) => {
                  const on = event.currentTarget.checked;
                  onChange(() => chooseFor(project.id, on ? entry.key : null));
                }}
              />
            ))}
          </Group>
        )}
        <Refusal error={change.error} />
        {!own && (
          <Text size="xs" c="dimmed">
            {t("profiles.shipped")}
          </Text>
        )}
      </Stack>
    </Paper>
  );
};
