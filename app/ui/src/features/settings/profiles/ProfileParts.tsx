import { type Catalog, type CatalogEntry, PERMISSION_WORDS, type PermissionWord, PROFILE_CHECKS, PROFILE_KEPT, PROFILE_PERMISSIONS, PROFILE_PICKS } from "@contracts/catalogs";
import { CHECK_TIMES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Box, Button, Group, Menu, SegmentedControl, Select, Stack, Text } from "@mantine/core";
import type { FactOption } from "@shared/catalogs/EntryForm";
import { useFactWords } from "@shared/catalogs/words";
import { useFormat } from "@shared/format";
import { useShiftLines } from "@shared/records/shift-lines";
import { TypedField } from "@shared/settings/fields/TypedField";
import { IconPlus, IconX } from "@tabler/icons-react";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { cadenceOf, cadenceWords } from "./cadence";
import classes from "./profiles.module.css";

const TIMES = Object.values(CHECK_TIMES);
/** What a cadence starts at when it needs a number: three items, half an hour. */
const COUNTS = { [CHECK_TIMES.items]: 3, [CHECK_TIMES.minutes]: 30 } as const;
const isCounted = (kind: string): kind is keyof typeof COUNTS => kind in COUNTS;

/** The permissions stand together as one part of a profile. */
const PERMISSIONS = "permissions";
type Kept = (typeof PROFILE_KEPT)[number];
type Pick = (typeof PROFILE_PICKS)[number]["fact"];
type Part = Pick | typeof PROFILE_CHECKS | Kept | typeof PERMISSIONS;
const KEPT: readonly Part[] = PROFILE_KEPT;
const PARTS: readonly Part[] = [...PROFILE_PICKS.map((pick) => pick.fact), PROFILE_CHECKS, ...PROFILE_KEPT, PERMISSIONS];
const isPick = (part: Part): part is Pick => PROFILE_PICKS.some((pick) => pick.fact === part);

/** The facts one part of a profile holds. */
const factsOf = (part: Part): readonly string[] => (part === PERMISSIONS ? PROFILE_PERMISSIONS : [part]);

const factOf = (entry: CatalogEntry, name: string): string => entry.facts.find((fact) => fact.name === name)?.value ?? "";
const holds = (entry: CatalogEntry, part: Part): boolean => factsOf(part).some((fact) => factOf(entry, fact) !== "");

const isPermissionWord = (value: string): value is PermissionWord => (Object.values(PERMISSION_WORDS) as readonly string[]).includes(value);

/** What a profile can pick for one of its facts: the entries of that fact's catalog, by title; null for a fact that picks none. */
export const pickOptions = (catalogs: readonly Catalog[], fact: string): readonly FactOption[] | null => {
  const pick = PROFILE_PICKS.find((each) => each.fact === fact);
  if (pick === undefined) return null;
  return (catalogs.find((catalog) => catalog.name === pick.catalog)?.entries ?? []).map((entry) => ({ value: entry.key, label: entry.title }));
};

interface PartsProps {
  readonly entry: CatalogEntry;
  readonly catalogs: readonly Catalog[];
}

const usePartName = () => {
  const { t } = useTranslation(NAMESPACES.settings);
  const words = useFactWords();
  return (part: Part): string => (part === PERMISSIONS ? t("profiles.permissions") : words.name(part));
};

/** What a profile that cannot change here sets, one line for each part it holds. */
export const PartsRead = ({ entry, catalogs }: Readonly<PartsProps>) => {
  const { t } = useTranslation(NAMESPACES.settings);
  const words = useFactWords();
  const format = useFormat();
  const lines = useShiftLines();
  const name = usePartName();
  const said = (part: Part): ReactNode => {
    if (part === PERMISSIONS) {
      const decided = PROFILE_PERMISSIONS.flatMap((category) => {
        const word = factOf(entry, category);
        return word === "" || word === PERMISSION_WORDS.project ? [] : [`${words.name(category)} · ${words.value(word)}`];
      });
      return decided.length === 0 ? t("profiles.permissionsOfProject") : format.names(decided);
    }
    const value = factOf(entry, part);
    if (part === PROFILE_CHECKS) {
      const checks = cadenceOf(value);
      return checks === null ? value : lines.checks(checks);
    }
    if (isPick(part)) return pickOptions(catalogs, part)?.find((option) => option.value === value)?.label ?? t("profiles.missing", { name: value });
    return <bdi className={classes.pattern}>{value}</bdi>;
  };
  const held = PARTS.filter((part) => holds(entry, part));
  return (
    <Stack gap={4}>
      {held.length === 0 && <Text size="sm" c="dimmed">{t("profiles.setsNothing")}</Text>}
      {held.map((part) => (
        <Text key={part} size="sm">
          <Text span inherit c="dimmed">
            {name(part)}:
          </Text>{" "}
          {said(part)}
        </Text>
      ))}
    </Stack>
  );
};

type EditProps = PartsProps & {
  readonly busy: boolean;
  /** Saves these facts of the profile; an empty one is taken out of it. */
  readonly onSave: (facts: Readonly<Record<string, string>>) => void;
};

const Cadence = ({ entry, label, busy, onSave }: Readonly<Omit<EditProps, "catalogs"> & { label: string }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tSettings } = useTranslation(NAMESPACES.settings);
  const checks = cadenceOf(factOf(entry, PROFILE_CHECKS));
  const count = checks?.count ?? null;
  const needsNumber = (typed: string): string | null => (Number.isInteger(Number(typed)) && Number(typed) >= 1 ? null : t("rules.needsNumber", { min: 1 }));
  return (
    <Group gap="xs" align="flex-start">
      <Select
        aria-label={label}
        size="xs"
        w={240}
        data={TIMES.map((time) => ({ value: time, label: t(`shift.checks.${time}`) }))}
        value={checks?.kind ?? null}
        placeholder={tSettings("profiles.choose")}
        onChange={(value) => {
          const kind = TIMES.find((time) => time === value);
          if (kind !== undefined) onSave({ [PROFILE_CHECKS]: cadenceWords({ kind, count: isCounted(kind) ? COUNTS[kind] : null }) });
        }}
        allowDeselect={false}
        disabled={busy}
      />
      {checks !== null && count !== null && (
        <TypedField label={t("shift.checks.count")} start={String(count)} number width={90} disabled={busy} check={needsNumber} onSave={(typed) => { onSave({ [PROFILE_CHECKS]: cadenceWords({ kind: checks.kind, count: Number(typed) }) }); }} />
      )}
    </Group>
  );
};

const Permissions = ({ entry, busy, onSave }: Readonly<Omit<EditProps, "catalogs">>) => {
  const words = useFactWords();
  return (
    <Stack gap="xs">
      {PROFILE_PERMISSIONS.map((category) => {
        const said = factOf(entry, category);
        return (
          <Group key={category} justify="space-between" wrap="wrap" gap="xs">
            <Text size="sm">{words.name(category)}</Text>
            <SegmentedControl
              size="xs"
              aria-label={words.name(category)}
              classNames={{ root: classes.words, label: classes.word }}
              disabled={busy}
              value={isPermissionWord(said) ? said : PERMISSION_WORDS.project}
              onChange={(value) => { onSave({ [category]: value }); }}
              data={Object.values(PERMISSION_WORDS).map((word) => ({ value: word, label: words.value(word) }))}
            />
          </Group>
        );
      })}
    </Stack>
  );
};

/** What a person's own profile sets: one field for each part it holds, each with a way to take it out, and a menu that adds one of the others. What is not here stays as the project has it. */
export const PartsEdit = ({ entry, catalogs, busy, onSave }: Readonly<EditProps>) => {
  const { t } = useTranslation(NAMESPACES.settings);
  const name = usePartName();
  /** The parts added and not filled in yet, so there is nothing to save for them. */
  const [opened, setOpened] = useState<readonly Part[]>([]);
  const shown = PARTS.filter((part) => holds(entry, part) || opened.includes(part));
  const rest = PARTS.filter((part) => !shown.includes(part));
  const takeOut = (part: Part) => {
    setOpened(opened.filter((each) => each !== part));
    if (holds(entry, part)) onSave(Object.fromEntries(factsOf(part).map((fact) => [fact, ""])));
  };
  const field = (part: Part): ReactNode => {
    if (part === PERMISSIONS) return <Permissions entry={entry} busy={busy} onSave={onSave} />;
    if (part === PROFILE_CHECKS) return <Cadence entry={entry} label={name(part)} busy={busy} onSave={onSave} />;
    const value = factOf(entry, part);
    if (!isPick(part)) {
      return <TypedField label={name(part)} start={value} width="100%" disabled={busy} check={(typed) => (typed.trim() === "" ? t("profiles.neededOrOut") : null)} onSave={(typed) => { onSave({ [part]: typed.trim() }); }} />;
    }
    const options = pickOptions(catalogs, part) ?? [];
    const isThere = options.some((option) => option.value === value);
    return (
      <Select
        aria-label={name(part)}
        size="xs"
        data={options}
        value={isThere ? value : null}
        placeholder={t("profiles.choose")}
        error={value === "" || isThere ? undefined : t("profiles.missing", { name: value })}
        onChange={(picked) => { if (picked !== null) onSave({ [part]: picked }); }}
        disabled={busy}
        searchable
        allowDeselect={false}
      />
    );
  };
  return (
    <Stack gap="sm">
      {shown.length === 0 && <Text size="sm" c="dimmed">{t("profiles.setsNothing")}</Text>}
      {shown.map((part) => (
        <Stack key={part} gap={4} data-testid="profile-part" data-part={part}>
          <Group justify="space-between" wrap="nowrap" gap="xs">
            <Text size="sm" fw={600}>
              {name(part)}
            </Text>
            <ActionIcon variant="subtle" color="gray" size="sm" aria-label={t("profiles.takeOut", { part: name(part) })} disabled={busy} onClick={() => { takeOut(part); }}>
              <IconX size={14} />
            </ActionIcon>
          </Group>
          <Box>{field(part)}</Box>
          {KEPT.includes(part) && (
            <Text size="xs" c="dimmed">
              {t(part === "protectedDirs" ? "profiles.keptFolders" : "profiles.keptPattern")}
            </Text>
          )}
          {part === "gates" && (
            <Text size="xs" c="dimmed">
              {t("profiles.gatesHint")}
            </Text>
          )}
        </Stack>
      ))}
      {rest.length > 0 && (
        <Menu position="bottom-start" withinPortal>
          <Menu.Target>
            <Button variant="default" size="xs" leftSection={<IconPlus size={14} />} disabled={busy} style={{ alignSelf: "flex-start" }}>
              {t("profiles.addPart")}
            </Button>
          </Menu.Target>
          <Menu.Dropdown>
            {rest.map((part) => (
              <Menu.Item key={part} onClick={() => { setOpened([...opened, part]); }}>
                {name(part)}
              </Menu.Item>
            ))}
          </Menu.Dropdown>
        </Menu>
      )}
    </Stack>
  );
};
