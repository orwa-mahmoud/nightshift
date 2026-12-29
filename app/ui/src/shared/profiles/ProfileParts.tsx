import { type Catalog, type CatalogFact, PERMISSION_WORDS, type PermissionWord, PROFILE_BRAINSTORM, PROFILE_CHECKS, PROFILE_EVIDENCE, PROFILE_KEPT, PROFILE_PERMISSIONS, PROFILE_PICKS, PROFILE_PLAN, PROFILE_REVIEW, PROFILE_SKILLS } from "@contracts/catalogs";
import { CHECK_TIMES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Box, Button, Group, Menu, SegmentedControl, Select, Stack, Text } from "@mantine/core";
import { pickOptions } from "@shared/catalogs/pick-options";
import { useFactWords } from "@shared/catalogs/words";
import { useFormat } from "@shared/format";
import { useShiftLines } from "@shared/records/shift-lines";
import { TypedField } from "@shared/settings/fields/TypedField";
import { IconPlus, IconX } from "@tabler/icons-react";
import { Fragment, type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { cadenceOf, cadenceWords } from "./cadence";
import { BrainstormField, EvidenceField, ReviewField, SkillsField, usePlanRoomWords } from "./PlanRoomFields";
import classes from "./profile-parts.module.css";

const TIMES = Object.values(CHECK_TIMES);
/** What a cadence starts at when it needs a number: three items, half an hour. */
const COUNTS = { [CHECK_TIMES.items]: 3, [CHECK_TIMES.minutes]: 30 } as const;
const isCounted = (kind: string): kind is keyof typeof COUNTS => kind in COUNTS;

/** What holds a profile's parts: an entry of the catalog, or the copy a plan or a shift keeps. */
interface Facts {
  readonly facts: readonly CatalogFact[];
}

/** The permissions stand together as one part of a profile. */
const PERMISSIONS = "permissions";
type Kept = (typeof PROFILE_KEPT)[number];
type Pick = (typeof PROFILE_PICKS)[number]["fact"];
/** The answers a profile gives to what the plan room asks, with the skills it brings, and the field that writes each. */
const ANSWERS = { [PROFILE_SKILLS]: SkillsField, [PROFILE_BRAINSTORM]: BrainstormField, [PROFILE_EVIDENCE]: EvidenceField, [PROFILE_REVIEW]: ReviewField } as const;
type Answer = keyof typeof ANSWERS;
const isAnswer = (part: Part): part is Answer => part in ANSWERS;
type Part = Pick | Answer | typeof PROFILE_CHECKS | Kept | typeof PERMISSIONS;
const KEPT: readonly Part[] = PROFILE_KEPT;
const PARTS: readonly Part[] = [...PROFILE_PICKS.map((pick) => pick.fact), PROFILE_SKILLS, PROFILE_BRAINSTORM, PROFILE_EVIDENCE, PROFILE_REVIEW, PROFILE_CHECKS, ...PROFILE_KEPT, PERMISSIONS];
/** What a profile sets on the plan, then what it sets on its shift. */
const GROUPS = ["plan", "shift"] as const;
type PartGroup = (typeof GROUPS)[number];
const groupOf = (part: Part): PartGroup => ((PROFILE_PLAN as readonly string[]).includes(part) ? "plan" : "shift");
/** `parts` under what they are for; a group with none is left out. */
const grouped = (parts: readonly Part[]): readonly { readonly group: PartGroup; readonly parts: readonly Part[] }[] => GROUPS.map((group) => ({ group, parts: parts.filter((part) => groupOf(part) === group) })).filter((each) => each.parts.length > 0);
const isPick = (part: Part): part is Pick => PROFILE_PICKS.some((pick) => pick.fact === part);

/** The facts one part of a profile holds. */
const factsOf = (part: Part): readonly string[] => (part === PERMISSIONS ? PROFILE_PERMISSIONS : [part]);

const factOf = (entry: Facts, name: string): string => entry.facts.find((fact) => fact.name === name)?.value ?? "";
const holds = (entry: Facts, part: Part): boolean => factsOf(part).some((fact) => factOf(entry, fact) !== "");

const isPermissionWord = (value: string): value is PermissionWord => (Object.values(PERMISSION_WORDS) as readonly string[]).includes(value);

interface PartsProps {
  readonly entry: Facts;
  readonly catalogs: readonly Catalog[];
}

const usePartName = () => {
  const { t } = useTranslation(NAMESPACES.settings);
  const words = useFactWords();
  return (part: Part): string => (part === PERMISSIONS ? t("profiles.permissions") : words.name(part));
};

/** The name of a group of parts, over them. */
const GroupName = ({ group }: Readonly<{ group: PartGroup }>) => {
  const { t } = useTranslation(NAMESPACES.settings);
  return <Text size="xs" c="dimmed" tt="uppercase" fw={600}>{t(`profiles.groups.${group}`)}</Text>;
};

/** What one fact of a profile says, in the person's words: a time for the checks, an entry by its title, or by what `missing` says of a key no catalog holds, a pattern as it is written. */
export const useFactSaid = (catalogs: readonly Catalog[], missing: (key: string) => string): ((fact: string, value: string) => ReactNode) => {
  const words = useFactWords();
  const format = useFormat();
  const lines = useShiftLines();
  const planRoom = usePlanRoomWords();
  return (fact, value) => {
    if ((PROFILE_PERMISSIONS as readonly string[]).includes(fact)) return words.value(value);
    const part = PARTS.find((each) => each === fact);
    if (part === undefined) return value;
    if (part === PROFILE_CHECKS) {
      const checks = cadenceOf(value);
      return checks === null ? value : lines.checks(checks);
    }
    if (isAnswer(part)) return format.names(planRoom[part](value));
    if (isPick(part)) return pickOptions(catalogs, part)?.find((option) => option.value === value)?.label ?? missing(value);
    return <bdi className={classes.pattern}>{value}</bdi>;
  };
};

/** What a profile that cannot change here sets, one line for each part it holds. */
export const PartsRead = ({ entry, catalogs }: Readonly<PartsProps>) => {
  const { t } = useTranslation(NAMESPACES.settings);
  const words = useFactWords();
  const format = useFormat();
  const name = usePartName();
  const factSaid = useFactSaid(catalogs, (key) => t("profiles.missing", { name: key }));
  const said = (part: Part): ReactNode => {
    if (part === PERMISSIONS) {
      const decided = PROFILE_PERMISSIONS.flatMap((category) => {
        const word = factOf(entry, category);
        return word === "" || word === PERMISSION_WORDS.project ? [] : [`${words.name(category)} · ${words.value(word)}`];
      });
      return decided.length === 0 ? t("profiles.permissionsOfProject") : format.names(decided);
    }
    return factSaid(part, factOf(entry, part));
  };
  const held = PARTS.filter((part) => holds(entry, part));
  return (
    <Stack gap="sm">
      {held.length === 0 && <Text size="sm" c="dimmed">{t("profiles.setsNothing")}</Text>}
      {grouped(held).map(({ group, parts }) => (
        <Stack key={group} gap={4} data-testid="profile-group" data-group={group}>
          <GroupName group={group} />
          {parts.map((part) => (
            <Text key={part} size="sm">
              <Text span inherit c="dimmed">
                {name(part)}:
              </Text>{" "}
              {said(part)}
            </Text>
          ))}
        </Stack>
      ))}
    </Stack>
  );
};

type EditProps = PartsProps & {
  readonly busy: boolean;
  /** Saves these facts of the profile; an empty one is taken out of it. */
  readonly onSave: (facts: Readonly<Record<string, string>>) => void;
  /** The parts that are changed elsewhere, so no field is drawn for them. */
  readonly without?: readonly string[];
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
export const PartsEdit = ({ entry, catalogs, busy, onSave, without = [] }: Readonly<EditProps>) => {
  const { t } = useTranslation(NAMESPACES.settings);
  const name = usePartName();
  /** The parts added and not filled in yet, so there is nothing to save for them. */
  const [opened, setOpened] = useState<readonly Part[]>([]);
  const offered = PARTS.filter((part) => !without.includes(part));
  const shown = offered.filter((part) => holds(entry, part) || opened.includes(part));
  const rest = offered.filter((part) => !shown.includes(part));
  const takeOut = (part: Part) => {
    setOpened(opened.filter((each) => each !== part));
    if (holds(entry, part)) onSave(Object.fromEntries(factsOf(part).map((fact) => [fact, ""])));
  };
  const field = (part: Part): ReactNode => {
    if (part === PERMISSIONS) return <Permissions entry={entry} busy={busy} onSave={onSave} />;
    if (part === PROFILE_CHECKS) return <Cadence entry={entry} label={name(part)} busy={busy} onSave={onSave} />;
    const value = factOf(entry, part);
    if (isAnswer(part)) {
      const Field = ANSWERS[part];
      return <Field label={name(part)} said={value} busy={busy} onSay={(words) => { onSave({ [part]: words }); }} />;
    }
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
    <Stack gap="md">
      {shown.length === 0 && <Text size="sm" c="dimmed">{t("profiles.setsNothing")}</Text>}
      {grouped(shown).map(({ group, parts }) => (
        <Stack key={group} gap="sm" data-testid="profile-group" data-group={group}>
          <GroupName group={group} />
          {parts.map((part) => (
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
            {grouped(rest).map(({ group, parts }) => (
              <Fragment key={group}>
                <Menu.Label>{t(`profiles.groups.${group}`)}</Menu.Label>
                {parts.map((part) => (
                  <Menu.Item key={part} onClick={() => { setOpened([...opened, part]); }}>
                    {name(part)}
                  </Menu.Item>
                ))}
              </Fragment>
            ))}
          </Menu.Dropdown>
        </Menu>
      )}
    </Stack>
  );
};
