import { CATALOG_ACTIONS, PROFILES_CATALOG, type Catalog, type ProfileUse } from "@contracts/catalogs";
import { NAMESPACES } from "@core/constants";
import { shortNameOf } from "@core/short-name";
import { Button, Group, Select, Stack, Switch, Text, TextInput } from "@mantine/core";
import { useCatalogs } from "@shared/catalogs/api";
import { Problems } from "@shared/catalogs/Problems";
import { PROFILE_PARAM, profilePath } from "@shared/catalogs/profile-path";
import { Refusal } from "@shared/catalogs/Refusal";
import { useCatalogActions } from "@shared/catalogs/use-catalog-actions";
import { useProjectNames } from "@shared/project-names";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate, useSearchParams } from "react-router";
import { useFound } from "../search";
import { changeProfiles, saveProfile, useProfileChange, useProfileUses } from "./api";
import { ProfileCard } from "./ProfileCard";
import { ProfileDialog } from "./ProfileDialog";

/** What a new profile that sets nothing yet is made from. No profile has this key. */
const EMPTY = "/";

/** The key a new profile is kept under: its name's short form, or, for a name with no Latin letter, the first number no profile has. */
const keyFor = (name: string, taken: readonly string[]): string => {
  const short = shortNameOf(name);
  if (short !== "" || name.trim() === "") return short;
  const numbered = taken.map((_, index) => `profile-${String(index + 1)}`);
  return numbered.find((key) => !taken.includes(key)) ?? `profile-${String(taken.length + 1)}`;
};

/** The profiles as cards, with the form that makes one from a copy. */
const Profiles = ({ catalog, catalogs, projects }: Readonly<{ catalog: Catalog; catalogs: readonly Catalog[]; projects: readonly ProfileUse[] }>) => {
  const { t } = useTranslation(NAMESPACES.settings);
  const { t: tCatalogs } = useTranslation(NAMESPACES.catalogs);
  const change = useProfileChange();
  const navigate = useNavigate();
  const [params] = useSearchParams();
  const asked = params.get(PROFILE_PARAM);
  const [name, setName] = useState("");
  const [from, setFrom] = useState<string>(EMPTY);
  const [showHidden, setShowHidden] = useState(false);
  const [editing, setEditing] = useState<string | null>(null);
  /** How often a copy was asked for; each time, its name is next to write. */
  const [copies, setCopies] = useState(0);
  const nameField = useRef<HTMLInputElement>(null);
  // Once the menu it was chosen in has closed, which would take the focus back from a field that has it already.
  useEffect(() => {
    if (copies > 0) nameField.current?.focus();
  }, [copies]);
  useCatalogActions(null, [catalog], (_, key) => {
    void navigate(profilePath(key), { replace: true });
    return true;
  });
  const { entries, problems } = catalog;
  // A broken profile is in its folder too, so its key is taken as well.
  const taken = [...entries.map((entry) => entry.key), ...problems.flatMap((problem) => (problem.key === null ? [] : [problem.key]))];
  const key = keyFor(name, taken);
  const isTaken = taken.includes(key);
  /** The profile the new one is a copy of; none for one that starts empty. */
  const source = entries.find((entry) => entry.key === from);
  const anyHidden = entries.some((entry) => entry.hiddenFor.length > 0);
  const shown = entries.filter((entry) => showHidden || entry.hiddenFor.length === 0 || entry.key === asked);
  const make = () => {
    change.mutate(async () => {
      if (source === undefined) {
        await changeProfiles({ action: CATALOG_ACTIONS.save, key, title: name.trim(), description: "", facts: {}, text: `# ${name.trim()}\n` });
        return;
      }
      await changeProfiles({ action: CATALOG_ACTIONS.copy, key: source.key, to: key });
      await saveProfile(key, name.trim(), source.description);
    }, { onSuccess: () => { setName(""); } });
  };
  return (
    <Stack gap="md">
      <Section>
        <Stack gap="md" data-setting>
          <Text size="sm" c="dimmed">
            {t("profiles.hint")}
          </Text>
          <form onSubmit={(event) => { event.preventDefault(); if (key !== "" && !isTaken) make(); }}>
            <Group align="flex-end" gap="sm" wrap="wrap">
              <TextInput ref={nameField} label={t("profiles.newName")} value={name} onChange={(event) => { setName(event.currentTarget.value); }} readOnly={change.isPending} error={isTaken ? t("profiles.taken") : undefined} dir="auto" />
              <Select w={260} maw="100%" label={t("profiles.startFrom")} data={[{ value: EMPTY, label: t("profiles.empty") }, ...entries.map((entry) => ({ value: entry.key, label: entry.title }))]} value={source?.key ?? EMPTY} onChange={(value) => { setFrom(value ?? EMPTY); }} allowDeselect={false} />
              <Button type="submit" disabled={key === "" || isTaken} loading={change.isPending}>
                {t("profiles.make")}
              </Button>
            </Group>
          </form>
          <Refusal error={change.error} />
        </Stack>
      </Section>
      <Problems problems={problems} onOpen={setEditing} />
      {anyHidden && <Switch size="sm" label={tCatalogs("filter.hidden")} checked={showHidden} onChange={(event) => { setShowHidden(event.currentTarget.checked); }} />}
      {shown.map((entry) => (
        <ProfileCard
          key={entry.key}
          entry={entry}
          catalog={catalog}
          catalogs={catalogs}
          projects={projects}
          asked={entry.key === asked}
          onEdit={() => { setEditing(entry.key); }}
          onCopy={() => {
            setFrom(entry.key);
            setCopies(copies + 1);
          }}
        />
      ))}
      {editing !== null && <ProfileDialog profileKey={editing} catalog={catalog} catalogs={catalogs} projects={projects} onChange={(run) => { change.mutate(run); }} onClose={() => { setEditing(null); }} />}
    </Stack>
  );
};

/**
 * The profiles: each sets the parts its person picked, such as the receipt, when the checks run or
 * the permissions, and leaves the rest to the project. This is the one place a person makes, names, changes, hides and
 * deletes them, and chooses which projects use each. A plan chooses its own when it is made.
 */
export const ProfilesSection = () => {
  const { t } = useTranslation(NAMESPACES.settings);
  const catalogs = useCatalogs(null);
  const uses = useProfileUses();
  const projectNames = useProjectNames();
  const all = catalogs.data?.catalogs ?? [];
  const profiles = all.find((catalog) => catalog.name === PROFILES_CATALOG);
  const found = useFound(t("groups.profiles.name"), t("groups.profiles.about"), ...(profiles?.entries ?? []).flatMap((entry) => [entry.title, entry.description]));
  if (!found) return null;
  return (
    <Stack gap="md" data-testid="profiles-section">
      <QueryState isPending={catalogs.isPending || uses.isPending} error={catalogs.error ?? uses.error} hasData={catalogs.data !== undefined && uses.data !== undefined} onRetry={() => { void catalogs.refetch(); void uses.refetch(); }}>
        {profiles !== undefined && <Profiles catalog={profiles} catalogs={all} projects={(uses.data?.projects ?? []).map((project) => ({ ...project, name: projectNames.get(project.id) ?? project.name }))} />}
      </QueryState>
    </Stack>
  );
};
