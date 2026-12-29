import type { CatalogEntry } from "@contracts/catalogs";
import type { SkillRef } from "@contracts/skills";
import { NAMESPACES } from "@core/constants";
import { NumberInput, Radio, Stack } from "@mantine/core";
import { CatalogPicks } from "@shared/catalogs/CatalogPicks";
import type { CatalogName, FactName } from "@shared/catalogs/words";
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
      {finding.sought === SOUGHT.ready && (
        <CatalogPicks projectId={projectId} catalog={READY_SHIFTS} label={t("new.find.ready")} placeholder={t("new.find.search")} unread={t("new.find.unread")} required picked={finding.ready.map((entry) => entry.key)} aboutOf={(entry) => entry.when} onPicked={(_, ready) => { onFinding({ ...finding, ready }); }} />
      )}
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
