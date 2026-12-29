import type { RuleSetting, RuleSettingsResponse } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Accordion, Badge, Box, Checkbox, Group, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { useRecordsName } from "@shared/projects/use-projects";
import { activeWhen, type ListFilters } from "@shared/table/active-filters";
import { ActiveFilters } from "@shared/table/ActiveFilters";
import { FilterPopover, SearchField, ShapeTools } from "@shared/table/TableTools";
import { InPageBar } from "@shared/ui/PageActions";
import { QueryState } from "@shared/ui/QueryState";
import { Part } from "@shared/ui/parts";
import { memo, type ReactNode, useDeferredValue, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { PROFILE_SETTING } from "./fields/ChoiceField";
import { isWide } from "./fields/SettingField";
import { HISTORY_RULES_SETTING } from "./history-rules";
import { groupOf, RULE_GROUPS, useRuleWords } from "./rule-words";
import { type SettingsPlace, useRuleSettings } from "./rules";
import { RuleSettingRow } from "./RuleSettingRow";
import { type Branch, branchesOf, isChangedByProject, isUnusedOlderName, settingsTree, type SettingsTree } from "./settings-tree";
import classes from "./settings.module.css";

interface PlaceProps {
  readonly projectId: string;
  /** What the project calls its records folder. */
  readonly records: string | undefined;
  readonly place: SettingsPlace;
  readonly tree: SettingsTree;
  /** Whether the shift has ended, so nothing can change any more. */
  readonly ended: boolean;
  /** The agents whose workers keep every tool, by the names a person reads. */
  readonly hostsWithoutToolSelection: readonly string[];
  /** What stands under the choice of a profile on a plan or a shift. */
  readonly underProfile?: ReactNode;
}

/** Settings side by side where there is room, each followed by the ones its choice makes count. */
const Branches = ({ branches, ...at }: PlaceProps & Readonly<{ branches: readonly Branch[] }>) => (
  <div className={classes.settings}>
    {branches.map(({ setting, under }) => (
      <div key={setting.name} className={classes.setting} data-wide={isWide(setting) || setting.name === HISTORY_RULES_SETTING}>
        <RuleSettingRow setting={setting} {...at} />
        {under.length > 0 && (
          <Box className={classes.under}>
            <Branches branches={under} {...at} />
          </Box>
        )}
      </div>
    ))}
  </div>
);

/** Whether a setting, or one that counts because of it, differs from the project's. */
const hasDiffering = ({ setting, under }: Branch): boolean => setting.differs || under.some(hasDiffering);

/** How many settings of a branch the project changed from what ships. */
const changedIn = ({ setting, under }: Branch): number => under.reduce((sum, each) => sum + changedIn(each), isChangedByProject(setting) ? 1 : 0);

/** Whether a setting chooses a worker's tools. */
const isToolSelection = ({ setting }: Branch): boolean => setting.name.startsWith("agents.toolSelection.");

/** The line that names the agents whose workers keep every tool, because their tools cannot be chosen; nothing when there are none. */
const KeepsEveryTool = ({ hosts }: Readonly<{ hosts: readonly string[] }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const format = useFormat();
  if (hosts.length === 0) return null;
  const named = format.either(hosts);
  return (
    <Text size="xs" c="dimmed" py={6} data-testid="keeps-every-tool">
      {t("rules.keepsEveryTool", { hosts: named })}
    </Text>
  );
};

/** Settings in their groups, each said in a line. They stand open while somebody looks for some of them. */
const Groups = ({ branches, isOpen, ...at }: PlaceProps & Readonly<{ branches: readonly Branch[]; isOpen: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const [open, setOpen] = useState<string[]>([]);
  const groups = RULE_GROUPS.map((group) => ({ group, held: branches.filter(({ setting }) => groupOf(setting.name) === group) })).filter(({ held }) => held.length > 0).map((each) => ({ ...each, changed: at.place.kind === "project" ? each.held.reduce((sum, branch) => sum + changedIn(branch), 0) : 0 }));
  return (
    // Without an animation, a search that opens every group lays the page out once.
    <Accordion className={classes.groups} multiple variant="separated" transitionDuration={0} keepMounted={false} value={isOpen ? groups.map(({ group }) => group) : open} onChange={setOpen}>
      {groups.map(({ group, held, changed }) => (
        <Accordion.Item key={group} value={group}>
          <Accordion.Control>
            <Group gap="xs">
              <Text size="sm" fw={600}>
                {t(`rules.groups.${group}`)}
              </Text>
              {changed > 0 && (
                <Badge size="xs" variant="light">
                  {t("rules.changed", { count: changed })}
                </Badge>
              )}
              {held.some(hasDiffering) && (
                <Badge size="xs" variant="light" color="orange">
                  {t("rules.differs")}
                </Badge>
              )}
            </Group>
            <Text size="xs" c="dimmed">
              {t(`rules.groupFor.${group}`)}
            </Text>
          </Accordion.Control>
          <Accordion.Panel>
            <Branches branches={held} {...at} />
            {held.some(isToolSelection) && <KeepsEveryTool hosts={at.hostsWithoutToolSelection} />}
          </Accordion.Panel>
        </Accordion.Item>
      ))}
    </Accordion>
  );
};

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
  return <Groups {...at} branches={branches} isOpen />;
};

/** The profile, what was changed at this place, the settings people change most, then every other one in its group. One changed now stays where it stands until the page is opened again. */
const FirstThenMore = ({ first, ...at }: PlaceProps & Readonly<{ first: readonly string[] }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { tree } = at;
  const isFirst = (setting: RuleSetting): boolean => tree.chainOf(setting).some(({ name }) => first.includes(name));
  const place = ({ setting }: Branch): number => first.indexOf(setting.name);
  const [changed] = useState(() => new Set(at.place.kind === "project" ? [] : tree.all.filter((setting) => setting.counts && setting.source === "own" && setting.name !== PROFILE_SETTING).flatMap(tree.chainOf).map(({ name }) => name)));
  const isProfile = (setting: RuleSetting): boolean => at.place.kind !== "project" && setting.name === PROFILE_SETTING;
  const isChanged = (setting: RuleSetting): boolean => tree.chainOf(setting).some(({ name }) => changed.has(name));
  const isPlaced = (setting: RuleSetting): boolean => isProfile(setting) || isChanged(setting);
  const madeFrom = branchesOf(tree, (setting) => setting.counts && isProfile(setting));
  const own = branchesOf(tree, (setting) => setting.counts && isChanged(setting));
  const top = branchesOf(tree, (setting) => setting.counts && isFirst(setting) && !isPlaced(setting)).toSorted((one, other) => place(one) - place(other));
  const rest = branchesOf(tree, (setting) => setting.counts && !isFirst(setting) && !isPlaced(setting));
  return (
    <>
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
      {rest.length > 0 && (
        <Part title={t("rules.rest")}>
          <Groups {...at} branches={rest} isOpen={false} />
        </Part>
      )}
    </>
  );
};

interface ListProps extends Omit<PlaceProps, "tree" | "ended" | "hostsWithoutToolSelection"> {
  readonly settings: RuleSettingsResponse;
  /** The words to look for; empty shows the first settings, then the rest in groups. */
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
  if (words === "" && !onlyDiffering) return <FirstThenMore {...at} first={settings.first} />;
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
 * stand first, and one that counts only with a choice stands under it while that choice is made. A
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
