import type { CatalogEntry } from "@contracts/catalogs";
import type { SkillRef } from "@contracts/skills";
import { NAMESPACES } from "@core/constants";
import { MultiSelect, NumberInput, Radio, Stack, Text } from "@mantine/core";
import { useCatalogs } from "@shared/catalogs/api";
import type { CatalogName, FactName } from "@shared/catalogs/words";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";

/** What an agent works on: anything that improves the project, its quality alone, or the ready shifts the person picks. */
const SOUGHT = { anything: "anything", quality: "quality", ready: "ready" } as const;

/** The work an agent is to put a shift together for. */
export interface FindRequest {
  readonly sought: keyof typeof SOUGHT;
  /** The keys of the ready shifts picked; none unless they are what is sought. */
  readonly ready: readonly string[];
  /** Null for work that ends when it is done. */
  readonly hours: number | null;
  /** The profile the shift works on, when it is not the project's own. */
  readonly profile: string | null;
  /** The skills its agent works with. */
  readonly skills: readonly SkillRef[];
}

/** The fewest hours an agent can look for work and do it. */
const FEWEST_HOURS = 1;

/** The catalog of the ready shifts, and the fact of one that ends with its hours alone. */
const READY_SHIFTS: CatalogName = "shifts";
const ENDING: FactName = "ending";
const OPEN_ENDED = "open-ended";

/** The outermost folder of an entry's key. */
const folderOf = (key: string): string => key.split("/")[0] ?? key;

/** The ready shifts of the project's catalog, for the person to pick one or more, each group under its title. */
const ReadyShifts = ({ projectId, picked, onPicked }: Readonly<{ projectId: string; picked: readonly CatalogEntry[]; onPicked: (picked: readonly CatalogEntry[]) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const catalogs = useCatalogs(projectId);
  if (catalogs.isError) return <StateView state={{ kind: "failed", message: t("new.find.unread"), onRetry: () => void catalogs.refetch() }} />;
  const catalog = catalogs.data?.catalogs.find((each) => each.name === READY_SHIFTS);
  const offered = (catalog?.entries ?? []).filter((entry) => entry.hiddenFor.length === 0);
  const entryAt = new Map(offered.map((entry) => [entry.key, entry]));
  const groups = catalog?.groups ?? [];
  const itemsOf = (belongs: (key: string) => boolean) => offered.filter((entry) => belongs(entry.key)).map((entry) => ({ value: entry.key, label: entry.title }));
  const data = [
    ...groups.map((group) => ({ group: group.title, items: itemsOf((key) => folderOf(key) === group.key) })),
    ...itemsOf((key) => !groups.some((group) => folderOf(key) === group.key)),
  ].filter((each) => !("items" in each) || each.items.length > 0);
  return (
    <MultiSelect
      label={t("new.find.ready")}
      placeholder={picked.length === 0 ? t("new.find.search") : undefined}
      required
      searchable
      disabled={catalogs.isPending}
      data={data}
      value={picked.map((entry) => entry.key)}
      onChange={(keys) => { onPicked(keys.flatMap((key) => entryAt.get(key) ?? [])); }}
      nothingFoundMessage={tCommon("states.noMatch")}
      renderOption={({ option }) => (
        <Stack gap={0}>
          <Text size="sm">{option.label}</Text>
          <Text size="xs" c="dimmed" lineClamp={2} dir="auto">{entryAt.get(option.value)?.when}</Text>
        </Stack>
      )}
    />
  );
};

/** What the person asked an agent to work on, as the window holds it while it is filled in. */
interface Finding {
  readonly sought: FindRequest["sought"];
  readonly ready: readonly CatalogEntry[];
  readonly hours: number | null;
}

/** What the window starts from: whatever helps, for hours the person still gives. */
export const NOTHING_SOUGHT: Finding = { sought: SOUGHT.anything, ready: [], hours: null };

/** Whether the work has no end of its own, so that only the hours end it. */
const needsHours = ({ sought, ready }: Finding): boolean =>
  sought !== SOUGHT.ready || ready.some((entry) => entry.facts.some((fact) => fact.name === ENDING && fact.value === OPEN_ENDED));

/** The work as an agent is asked for it, or null while something it needs is not filled in. */
export const requestOf = (finding: Finding, profile: string | null, skills: readonly SkillRef[]): FindRequest | null => {
  const { sought, ready, hours } = finding;
  if (sought === SOUGHT.ready && ready.length === 0) return null;
  if (hours === null ? needsHours(finding) : hours < FEWEST_HOURS) return null;
  return { sought, ready: sought === SOUGHT.ready ? ready.map((entry) => entry.key) : [], hours, profile, skills };
};

/** What an agent works on: what it finds by itself, or the ready shifts the person picks; and for how many hours. */
export const FindFields = ({ projectId, finding, onFinding }: Readonly<{ projectId: string; finding: Finding; onFinding: (finding: Finding) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const timed = needsHours(finding);
  return (
    <>
      <Radio.Group label={t("new.find.sought")} value={finding.sought} onChange={(sought) => { onFinding({ ...finding, sought }); }}>
        <Stack gap="xs" mt={6}>
          {Object.values(SOUGHT).map((value) => <Radio key={value} value={value} label={t(`new.find.choice.${value}.name`)} description={t(`new.find.choice.${value}.about`)} />)}
        </Stack>
      </Radio.Group>
      {finding.sought === SOUGHT.ready && <ReadyShifts projectId={projectId} picked={finding.ready} onPicked={(ready) => { onFinding({ ...finding, ready }); }} />}
      <NumberInput
        label={t("new.find.hours")}
        description={timed ? undefined : t("new.find.untilDone")}
        required={timed}
        value={finding.hours ?? ""}
        onChange={(value) => { onFinding({ ...finding, hours: typeof value === "number" ? value : null }); }}
        min={FEWEST_HOURS}
        allowDecimal={false}
        allowNegative={false}
      />
    </>
  );
};
