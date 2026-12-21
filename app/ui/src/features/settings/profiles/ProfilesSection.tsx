import {
  CATALOG_ACTIONS,
  CATALOG_KEY_PARAM,
  CATALOG_SCOPES,
  CATALOG_SOURCES,
  CATALOGS_PATHS,
  PERMISSION_WORDS,
  PROFILE_PERMISSIONS,
  PROFILE_PICKS,
  PROFILES_CATALOG,
  RECOMMENDED_PROFILE,
  type Catalog,
  type CatalogChange,
  type CatalogChangeResult,
  type CatalogEntry,
  type CatalogEntryDetail,
  type CatalogsResponse,
  type PermissionWord,
  type ProfileChoice,
  type ProfileUse,
  type ProfileUsesResponse,
} from "@contracts/catalogs";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Badge, Button, Checkbox, Group, Paper, SegmentedControl, Select, SimpleGrid, Stack, Text, TextInput } from "@mantine/core";
import { errorCodeOf, getJson, sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";

/** The catalogs every project reads, cached where the Catalogs page keeps them. */
const COMMON = "common";

const useCommonCatalogs = () =>
  useQuery({ queryKey: QUERY_KEYS.catalogs(COMMON), queryFn: ({ signal }) => getJson<CatalogsResponse>(CATALOGS_PATHS.common, signal) });

const useProfileUses = () =>
  useQuery({ queryKey: QUERY_KEYS.profileUses, queryFn: ({ signal }) => getJson<ProfileUsesResponse>(CATALOGS_PATHS.profileUses, signal) });

/** A change to the person's own profiles, or a project's choice; every catalog read is fetched again after it. */
const useProfileChange = () => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (run: () => Promise<unknown>) => run(),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: QUERY_KEYS.allCatalogs }),
  });
};

const changeProfiles = (change: CatalogChange) =>
  sendJson<CatalogChangeResult>(fillPath(CATALOGS_PATHS.commonChanges, { catalog: PROFILES_CATALOG }), "POST", change);

/** The text of the person's profile at `key`, as its file holds it now. */
const profileText = async (key: string): Promise<string> => {
  const query = new URLSearchParams({ [CATALOG_KEY_PARAM]: key }).toString();
  const detail = await getJson<CatalogEntryDetail>(`${fillPath(CATALOGS_PATHS.commonEntry, { catalog: PROFILES_CATALOG })}?${query}`);
  return detail.text;
};

/** Saves the person's profile at `key` with its heading and the facts given, on the text its file holds now. */
const saveProfile = async (key: string, title: string, description: string, facts: Readonly<Record<string, string>> = {}) =>
  changeProfiles({ action: CATALOG_ACTIONS.save, scope: CATALOG_SCOPES.person, key, title, description, facts, text: await profileText(key) });

const chooseFor = (projectId: string, profile: string | null) =>
  sendJson<ProfileChoice>(fillPath(CATALOGS_PATHS.projectProfile, { projectId }), "POST", { profile } satisfies ProfileChoice);

/** The key a profile named `name` is kept under: its words in lowercase, joined by hyphens. */
const keyFor = (name: string): string =>
  name
    .toLowerCase()
    .split(/[^a-z0-9]+/)
    .filter((word) => word !== "")
    .join("-");

const factOf = (entry: CatalogEntry, name: string): string => entry.facts.find((fact) => fact.name === name)?.value ?? "";

const isPermissionWord = (value: string): value is PermissionWord => (Object.values(PERMISSION_WORDS) as readonly string[]).includes(value);

/** One profile: its picks, its permissions and the projects that use it. A shipped one is read-only and can be copied. */
const ProfileCard = ({ entry, catalogs, uses, busy, onChange }: Readonly<{
  entry: CatalogEntry;
  catalogs: readonly Catalog[];
  uses: readonly ProfileUse[];
  busy: boolean;
  onChange: (run: () => Promise<unknown>) => void;
}>) => {
  const { t } = useTranslation(NAMESPACES.settings);
  const { t: tCatalogs } = useTranslation(NAMESPACES.catalogs);
  const own = entry.source === CATALOG_SOURCES.person;
  const save = (fact: string, value: string) => {
    onChange(() => saveProfile(entry.key, entry.title, entry.description, { [fact]: value }));
  };
  const options = (catalog: string) => (catalogs.find((one) => one.name === catalog)?.entries ?? []).map((one) => ({ value: one.key, label: one.title }));
  /** The permissions it settles itself; every other one is the project's to say. */
  const decided = PROFILE_PERMISSIONS.flatMap((category) => {
    const word = factOf(entry, category);
    return isPermissionWord(word) && word !== PERMISSION_WORDS.project ? [{ category, word }] : [];
  });
  return (
    <Paper withBorder p="md" radius="md" data-testid={`profile-${entry.key}`}>
      <Stack gap="sm">
        <Group justify="space-between" wrap="nowrap">
          <Stack gap={0}>
            <Text fw={600}>{entry.title}</Text>
            {entry.description !== "" && (
              <Text size="sm" c="dimmed">
                {entry.description}
              </Text>
            )}
          </Stack>
          <Badge variant="light">{tCatalogs(`sources.${entry.source}`)}</Badge>
        </Group>
        {own ? (
          <>
            <SimpleGrid cols={{ base: 1, sm: 2 }} spacing="sm">
              {PROFILE_PICKS.map((pick) => (
                <Select
                  key={pick.fact}
                  label={tCatalogs(`facts.${pick.fact}`)}
                  data={options(pick.catalog)}
                  value={factOf(entry, pick.fact) || null}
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
                    styles={{ root: { flex: "none" }, label: { whiteSpace: "nowrap", overflowWrap: "normal" } }}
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
            {PROFILE_PICKS.map((pick) => (
              <Text key={pick.fact} size="sm">
                <Text span inherit c="dimmed">
                  {tCatalogs(`facts.${pick.fact}`)}:
                </Text>{" "}
                {options(pick.catalog).find((option) => option.value === factOf(entry, pick.fact))?.label ?? factOf(entry, pick.fact)}
              </Text>
            ))}
            <Text size="sm">
              <Text span inherit c="dimmed">
                {t("profiles.permissions")}:
              </Text>{" "}
              {decided.length === 0 ? t("profiles.permissionsOfProject") : decided.map(({ category, word }) => [tCatalogs(`facts.${category}`), tCatalogs(`factValues.${word}`)].join(" · ")).join(", ")}
            </Text>
          </Stack>
        )}
        <Text size="sm" fw={600}>
          {t("profiles.projects")}
        </Text>
        {uses.length === 0 ? (
          <Text size="sm" c="dimmed">
            {t("profiles.noProjects")}
          </Text>
        ) : (
          <Group gap="md">
            {uses.map((project) => (
              <Checkbox
                key={project.id}
                label={project.name}
                checked={project.profile === entry.key}
                disabled={busy}
                onChange={(event) => {
                  const on = event.currentTarget.checked;
                  onChange(() => chooseFor(project.id, on ? entry.key : null));
                }}
              />
            ))}
          </Group>
        )}
        {!own && (
          <Text size="xs" c="dimmed">
            {t("profiles.shipped")}
          </Text>
        )}
      </Stack>
    </Paper>
  );
};

/**
 * The profiles: each names one plan item, plan contract, receipt and morning report, and the
 * permissions a shift runs with. The person makes their own from a copy of one, picks each part,
 * and chooses which projects use it. A plan chooses its own when it is made.
 */
export const ProfilesSection = () => {
  const { t } = useTranslation(NAMESPACES.settings);
  const { t: tCommon } = useTranslation();
  const catalogs = useCommonCatalogs();
  const uses = useProfileUses();
  const change = useProfileChange();
  const [name, setName] = useState("");
  const [from, setFrom] = useState<string>(RECOMMENDED_PROFILE);
  const all = catalogs.data?.catalogs ?? [];
  const profiles = all.find((catalog) => catalog.name === PROFILES_CATALOG)?.entries ?? [];
  // A name with no Latin letter still needs a key a command can take.
  const key = keyFor(name) || (name.trim() === "" ? "" : `profile-${String(profiles.length + 1)}`);
  const taken = profiles.some((entry) => entry.key === key);
  const make = () => {
    const title = name.trim();
    change.mutate(async () => {
      await changeProfiles({ action: CATALOG_ACTIONS.copy, scope: CATALOG_SCOPES.person, key: from, to: key });
      const source = profiles.find((entry) => entry.key === from);
      await saveProfile(key, title, source?.description ?? "");
    }, { onSuccess: () => { setName(""); } });
  };
  return (
    <Section title={t("profiles.title")}>
      <Stack gap="md" data-testid="profiles-section">
        <Text size="sm" c="dimmed">
          {t("profiles.hint")}
        </Text>
        <QueryState isPending={catalogs.isPending || uses.isPending} error={catalogs.error ?? uses.error} hasData={catalogs.data !== undefined && uses.data !== undefined} onRetry={() => { void catalogs.refetch(); void uses.refetch(); }}>
          <Stack gap="md">
            {profiles.map((entry) => (
              <ProfileCard key={entry.key} entry={entry} catalogs={all} uses={uses.data?.projects ?? []} busy={change.isPending} onChange={(run) => { change.mutate(run); }} />
            ))}
            <Group align="flex-end" gap="sm" wrap="wrap">
              <TextInput label={t("profiles.newName")} value={name} onChange={(event) => { setName(event.currentTarget.value); }} error={taken ? t("profiles.taken") : undefined} />
              <Select label={t("profiles.copyOf")} data={profiles.map((entry) => ({ value: entry.key, label: entry.title }))} value={from} onChange={(value) => { setFrom(value ?? RECOMMENDED_PROFILE); }} allowDeselect={false} />
              <Button onClick={make} disabled={key === "" || taken} loading={change.isPending}>
                {t("profiles.make")}
              </Button>
            </Group>
          </Stack>
        </QueryState>
        {change.error !== null && (
          <Text size="sm" c="red" role="alert">
            {tCommon(`errors.${errorCodeOf(change.error)}`)}
          </Text>
        )}
      </Stack>
    </Section>
  );
};
