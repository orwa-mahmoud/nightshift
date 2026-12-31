import { NAMESPACES } from "@core/constants";
import { Stack, Text, Title, UnstyledButton } from "@mantine/core";
import { IconArchive, IconBooks, IconFileText, IconFolder, IconHeartbeat, IconMessageQuestion, IconPlayerPlay, IconShield, IconStar, IconUsers, type TablerIcon } from "@tabler/icons-react";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { Branches, type PlaceProps } from "./Branches";
import { groupOf, RULE_GROUPS, type RuleGroup } from "./rule-words";
import { type Branch, isChangedByProject } from "./settings-tree";
import classes from "./settings.module.css";

/** The subject that holds what people change most. */
const MOST = "most";
type Subject = typeof MOST | RuleGroup;

const ICONS: Readonly<Record<Subject, TablerIcon>> = {
  [MOST]: IconStar,
  shift: IconPlayerPlay,
  questions: IconMessageQuestion,
  place: IconFolder,
  watch: IconHeartbeat,
  guards: IconShield,
  records: IconFileText,
  archive: IconArchive,
  agents: IconUsers,
  catalogs: IconBooks,
};

/** The groups that hold any of these settings, in the order a person needs them. */
export const heldGroups = (branches: readonly Branch[]): readonly { readonly group: RuleGroup; readonly held: readonly Branch[] }[] =>
  RULE_GROUPS.map((group) => ({ group, held: branches.filter(({ setting }) => groupOf(setting.name) === group) })).filter(({ held }) => held.length > 0);

/** The title of a group, what it is for, and its settings. */
export const GroupPanel = ({ group, held, ...at }: PlaceProps & Readonly<{ group: RuleGroup; held: readonly Branch[] }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  return (
    <Stack gap="xs" component="section" aria-label={t(`rules.groups.${group}`)}>
      <div>
        <Title order={3} size="h5">{t(`rules.groups.${group}`)}</Title>
        <Text size="sm" c="dimmed">{t(`rules.groupFor.${group}`)}</Text>
      </div>
      <Branches {...at} branches={held} />
    </Stack>
  );
};

/** The subjects in a list that stays as it is, and the settings of the one chosen beside it. `most` is what the first subject shows, and null leaves that subject out. */
export const Subjects = ({ branches, most, ...at }: PlaceProps & Readonly<{ branches: readonly Branch[]; most: ReactNode }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const groups = heldGroups(branches);
  const [chosen, setChosen] = useState<Subject>(MOST);
  /** How many settings of a branch differ from what they start from. */
  const changedIn = ({ setting, under }: Branch): number => {
    const differs = at.place.kind === "project" ? isChangedByProject(setting) : setting.differs;
    return under.reduce((sum, each) => sum + changedIn(each), differs ? 1 : 0);
  };
  const open = groups.find(({ group }) => group === chosen) ?? (most === null ? groups[0] : undefined);
  const shown: Subject = open?.group ?? MOST;
  const subjects: readonly { readonly subject: Subject; readonly name: string; readonly changed: number }[] = [
    ...(most === null ? [] : [{ subject: MOST, name: t("rules.first"), changed: 0 } as const]),
    ...groups.map(({ group, held }) => ({ subject: group, name: t(`rules.groups.${group}`), changed: held.reduce((sum, branch) => sum + changedIn(branch), 0) })),
  ];
  return (
    <div className={classes.room}>
      <div className={classes.sides}>
        <nav className={classes.subjects} aria-label={t("rules.subjects")}>
          {subjects.map(({ subject, name, changed }) => {
            const Icon = ICONS[subject];
            return (
              <UnstyledButton key={subject} className={classes.subject} aria-current={subject === shown} data-subject={subject} onClick={() => { setChosen(subject); }}>
                <Icon size={18} aria-hidden />
                <span>
                  {name}
                  {changed > 0 && <span className={classes.changed}>{t("rules.changed", { count: changed })}</span>}
                </span>
              </UnstyledButton>
            );
          })}
        </nav>
        <div className={classes.chosen}>{open === undefined ? most : <GroupPanel key={open.group} {...at} {...open} />}</div>
      </div>
    </div>
  );
};
