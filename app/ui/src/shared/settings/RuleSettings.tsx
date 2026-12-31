import type { RuleSetting, RuleSettingsResponse } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Checkbox, Group, Stack, Text } from "@mantine/core";
import { useRecordsName } from "@shared/projects/use-projects";
import { activeWhen, type ListFilters } from "@shared/table/active-filters";
import { ActiveFilters } from "@shared/table/ActiveFilters";
import { FilterPopover, SearchField, ShapeTools } from "@shared/table/TableTools";
import { InPageBar } from "@shared/ui/PageActions";
import { QueryState } from "@shared/ui/QueryState";
import { Part } from "@shared/ui/parts";
import { memo, type ReactNode, useDeferredValue, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Branches, type PlaceProps } from "./Branches";
import { PROFILE_SETTING } from "./fields/ChoiceField";
import { useRuleWords } from "./rule-words";
import { type SettingsPlace, useRuleSettings } from "./rules";
import { type Branch, branchesOf, isUnusedOlderName, settingsTree } from "./settings-tree";
import { GroupPanel, heldGroups, Subjects } from "./Subjects";
import classes from "./settings.module.css";

/** The settings `isWanted` takes, wherever they are, each under the choice it counts with. */
const Found = ({ isWanted, nothing, ...at }: PlaceProps & Readonly<{ isWanted: (setting: RuleSetting) => boolean; nothing: string }>) => {
  const { tree } = at;
  const shown = new Set(tree.all.filter(isWanted).flatMap(tree.chainOf).map((setting) => setting.name));
  const branches = branchesOf(tree, (setting) => shown.has(setting.name));
  if (branches.length === 0) {
    return (
      <Text size="sm" c="dimmed">
        {nothing}
      </Text>
    );
  }
  return (
    <div className={classes.room}>
      <Stack gap="lg" className={classes.found}>
        {heldGroups(branches).map((each) => (
          <GroupPanel key={each.group} {...at} {...each} />
        ))}
      </Stack>
    </div>
  );
};

/** The profile, what was changed at this place and the settings people change most, then every setting by its subject. One changed now stays where it stands until the page is opened again. */
const FirstThenSubjects = ({ first, ...at }: PlaceProps & Readonly<{ first: readonly string[] }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { tree } = at;
  const isFirst = (setting: RuleSetting): boolean => tree.chainOf(setting).some(({ name }) => first.includes(name));
  const place = ({ setting }: Branch): number => first.indexOf(setting.name);
  const [changed] = useState(() => new Set(at.place.kind === "project" ? [] : tree.all.filter((setting) => setting.counts && setting.source === "own" && setting.name !== PROFILE_SETTING).flatMap(tree.chainOf).map(({ name }) => name)));
  const isProfile = (setting: RuleSetting): boolean => at.place.kind !== "project" && setting.name === PROFILE_SETTING;
  const isChanged = (setting: RuleSetting): boolean => tree.chainOf(setting).some(({ name }) => changed.has(name));
  const madeFrom = branchesOf(tree, (setting) => setting.counts && isProfile(setting));
  const own = branchesOf(tree, (setting) => setting.counts && isChanged(setting));
  const top = branchesOf(tree, (setting) => setting.counts && isFirst(setting) && !isProfile(setting) && !isChanged(setting)).toSorted((one, other) => place(one) - place(other));
  const every = branchesOf(tree, (setting) => setting.counts && !isProfile(setting));
  const hasMost = madeFrom.length + own.length + top.length > 0 || Boolean(at.underProfile);
  const most = hasMost ? (
    <Stack gap="lg">
      {madeFrom.length > 0 && <Branches {...at} branches={madeFrom} />}
      {at.underProfile}
      {own.length > 0 && at.place.kind !== "project" && (
        <Part title={t(`rules.changedHere.${at.place.kind}`)}>
          <Branches {...at} branches={own} />
        </Part>
      )}
      {top.length > 0 && (
        <Part title={t("rules.first")}>
          <Branches {...at} branches={top} />
        </Part>
      )}
    </Stack>
  ) : null;
  return <Subjects {...at} branches={every} most={most} />;
};

interface ListProps extends Omit<PlaceProps, "tree" | "ended" | "hostsWithoutToolSelection"> {
  readonly settings: RuleSettingsResponse;
  /** The words to look for; empty shows the first settings, and every other one by its subject. */
  readonly search: string;
  readonly onlyDiffering: boolean;
}

/** `text` as the search compares it: a word is found with its hyphen or without it. */
const folded = (text: string): string => text.toLocaleLowerCase().replace(/(?<=\p{L})-(?=\p{L})/gu, "");

const SettingsList = memo(function SettingsList({ settings, search, onlyDiffering, ...where }: ListProps) {
  const { t } = useTranslation(NAMESPACES.plans);
  const { words: wordsOf } = useRuleWords();
  const tree = useMemo(() => settingsTree(settings.settings.filter((setting) => !isUnusedOlderName(setting))), [settings]);
  const at = { ...where, tree, ended: settings.ended, hostsWithoutToolSelection: settings.hostsWithoutToolSelection };
  const words = folded(search.trim());
  if (words === "" && !onlyDiffering) return <FirstThenSubjects {...at} first={settings.first} />;
  const isFound = (setting: RuleSetting): boolean => {
    const own = wordsOf(setting.name, where.records);
    const said = folded([setting.name, own?.name, own?.hint ?? setting.description].join(" "));
    return words.split(/\s+/).every((word) => said.includes(word));
  };
  return <Found {...at} isWanted={(setting) => (!onlyDiffering || setting.differs) && isFound(setting)} nothing={t(onlyDiffering && words === "" ? "rules.noneDiffer" : "rules.noMatch")} />;
});

/**
 * The settings that have an effect at one place: the project's own, or a waiting plan's or a shift's,
 * which start from the project's and hold a change for themselves alone. Those people change most
 * stand first, every subject is one press away in a list that does not move, and a setting that
 * counts only with a choice stands under it while that choice is made. A
 * plan or a shift also shows which differ from the project, and a shift that has ended shows what was
 * in force. A screen that has a search of its own passes its words as `search`, and no second field
 * is drawn. A letter shows as it is typed, and the settings follow once the computer has time for
 * them. `opensAt` names a setting a link leads to: the search starts with it, and clearing the search
 * shows the rest. `underProfile` stands below the choice of a profile, on a plan or a shift.
 */
export const RuleSettings = ({ projectId, place, search, opensAt = null, underProfile }: Readonly<{ projectId: string; place: SettingsPlace; search?: string; opensAt?: string | null; underProfile?: ReactNode }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { words } = useRuleWords();
  const settings = useRuleSettings(projectId, place);
  const records = useRecordsName(projectId);
  const [typed, setTyped] = useState(() => (opensAt === null ? "" : (words(opensAt, undefined)?.name ?? opensAt)));
  const found = useDeferredValue(typed);
  const [onlyDiffering, setOnlyDiffering] = useState(false);
  const { data } = settings;
  // The project's own settings are the page, so their search is in its bar; a plan's or a shift's are one part of theirs.
  const inBar = place.kind === "project";
  const showEvery = () => { setOnlyDiffering(false); };
  const active = activeWhen(onlyDiffering, () => ({ id: "differs", name: t("rules.shown"), value: t("rules.onlyDiffering", { number: data?.settings.filter((setting) => setting.differs).length ?? 0 }), remove: showEvery }));
  const filters: ListFilters = { active, clear: onlyDiffering ? showEvery : undefined };
  const field = <SearchField label={t("rules.search")} value={typed} onChange={setTyped} />;
  return (
    <QueryState isPending={settings.isPending} error={settings.error} hasData={data?.settings !== undefined} onRetry={() => void settings.refetch()}>
      {data?.settings !== undefined && (
        <Stack gap="sm" data-testid="rule-settings" data-place={place.kind} data-ended={data.ended}>
          <Text size="sm" c="dimmed">
            {t(data.ended ? "rules.ended" : `rules.intro.${place.kind}`)}
          </Text>
          {search === undefined && inBar && <InPageBar slot="search">{field}</InPageBar>}
          {!inBar && (
            <Group gap="md" align="center" wrap="wrap">
              {search === undefined && field}
              <ShapeTools>
                <FilterPopover filters={filters}>
                  <Checkbox size="xs" label={t("rules.onlyDiffering", { number: data.settings.filter((setting) => setting.differs).length })} checked={onlyDiffering} onChange={(event) => { setOnlyDiffering(event.currentTarget.checked); }} />
                </FilterPopover>
              </ShapeTools>
            </Group>
          )}
          <ActiveFilters filters={filters} />
          <SettingsList projectId={projectId} records={records} place={place} settings={data} search={search ?? found} onlyDiffering={onlyDiffering} underProfile={underProfile} />
        </Stack>
      )}
    </QueryState>
  );
};
