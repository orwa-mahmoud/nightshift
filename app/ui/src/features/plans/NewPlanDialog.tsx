import type { PlanProfile, PlanTemplate } from "@contracts/plans";
import type { SkillRef } from "@contracts/skills";
import { NAMESPACES } from "@core/constants";
import { Alert, Button, Radio, Select, SimpleGrid, Stack, Text, TextInput, ThemeIcon } from "@mantine/core";
import { isRecord } from "@shared/catalog/arguments";
import { useActionClick } from "@shared/catalog/use-action-click";
import { TeammatesLack } from "@shared/catalogs/TeammatesLack";
import { useFormat } from "@shared/format";
import { useNameTaken } from "@shared/plans/use-plans";
import { PermissionsNote } from "@shared/settings/PermissionsNote";
import { PROJECT_SETTINGS } from "@shared/settings/rules";
import { withSkill } from "@shared/skills/api";
import { ChosenSkills } from "@shared/skills/ChosenSkills";
import { ImportSkillDialog } from "@shared/skills/ImportSkillDialog";
import { Dialog } from "@shared/ui/Dialog";
import { DialogFooter } from "@shared/ui/DialogFooter";
import { StateView } from "@shared/ui/StateView";
import { IconMessages, IconPencil, IconSparkles } from "@tabler/icons-react";
import { useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { PLAN_ACTIONS } from "./action-keys";
import { FindFields, type FindRequest, NOTHING_SOUGHT, requestOf } from "./FindFields";
import styles from "./new-plan.module.css";

/** What a new plan takes, by catalog key; the profile only when it is not the one in use. */
export interface PlanPicks {
  readonly contract: string;
  readonly itemTemplate: string;
  readonly profile: string | null;
}

/** The ways to begin a plan, in the order they are offered. */
const WAYS = { agent: "agent", hand: "hand", find: "find" } as const;
type Way = keyof typeof WAYS;
const ICONS = { agent: IconMessages, hand: IconPencil, find: IconSparkles } as const;

/** The window's width; a narrower screen takes it all. */
const WIDTH = "60rem";
/** The window's own width at which the ways stand side by side. */
const WAYS_BESIDE = { base: 1, "44rem": 3 } as const;
/** The window's own width at which what a way asks stands beside what its shift may do. */
const ASKED_BESIDE = { base: 1, "44rem": 2 } as const;

/** The key of the entry in use, the one offered first; empty when the catalog holds none. */
const inUse = (all: readonly { key: string; inUse: boolean }[]): string => (all.find((entry) => entry.inUse) ?? all[0])?.key ?? "";

/** `wanted` when the catalog holds it, else `fallback`. */
const held = (all: readonly PlanTemplate[], wanted: string | null, fallback: string): string =>
  wanted !== null && all.some((entry) => entry.key === wanted) ? wanted : fallback;

const choices = (all: readonly { key: string; title: string }[]) => all.map((entry) => ({ value: entry.key, label: entry.title }));

/** The ways as cards, one of them chosen. */
const WayCards = ({ way, onWay }: Readonly<{ way: Way; onWay: (way: Way) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const id = useId();
  return (
    <Radio.Group value={way} onChange={onWay} aria-label={t("new.choose.title")}>
      <SimpleGrid type="container" cols={WAYS_BESIDE} spacing="sm">
        {Object.values(WAYS).map((each) => {
          const Icon = ICONS[each];
          return (
            <Radio.Card key={each} value={each} radius="md" className={styles.way} aria-label={t(`new.${each}.title`)} aria-describedby={`${id}-${each}`}>
              <ThemeIcon size={38} radius="md" variant={each === way ? "filled" : "light"} aria-hidden>
                <Icon size={20} />
              </ThemeIcon>
              <Stack gap={2}>
                <Text fw={600}>{t(`new.${each}.title`)}</Text>
                <Text id={`${id}-${each}`} size="sm" c="dimmed">{t(`new.${each}.about`)}</Text>
              </Stack>
            </Radio.Card>
          );
        })}
      </SimpleGrid>
    </Radio.Group>
  );
};

/**
 * What a new plan takes from the catalogs. It starts from the profile, plan contract and plan item template in use. Choosing
 * a profile chooses the contract and item template it picks, which can still be changed.
 */
const usePicks = (contracts: readonly PlanTemplate[], items: readonly PlanTemplate[], profiles: readonly PlanProfile[]) => {
  // What the person picked; until then, what the catalogs have in use, which may be read after the window opened.
  const [picked, setPicked] = useState<{ readonly profile?: string; readonly contract?: string; readonly itemTemplate?: string }>({});
  const projectProfile = inUse(profiles);
  const templatesOf = (key: string) => {
    const of = profiles.find((entry) => entry.key === key);
    return { contract: held(contracts, of?.contract ?? null, inUse(contracts)), itemTemplate: held(items, of?.itemTemplate ?? null, inUse(items)) };
  };
  const profile = picked.profile ?? projectProfile;
  const { contract, itemTemplate } = { ...templatesOf(projectProfile), ...picked };
  const chosen = profiles.find((entry) => entry.key === profile);
  const lacks = (all: readonly PlanTemplate[], wanted: string | null | undefined) => wanted != null && !all.some((entry) => entry.key === wanted);
  const asks = contracts.length > 1 || items.length > 1 || profiles.length > 1;
  const picks: PlanPicks | null = asks ? { contract, itemTemplate, profile: profile === projectProfile ? null : profile } : null;
  return {
    profile,
    chosen,
    contract,
    itemTemplate,
    picks,
    missing: lacks(contracts, chosen?.contract) || lacks(items, chosen?.itemTemplate),
    chooseProfile: (key: string) => { setPicked({ profile: key, ...templatesOf(key) }); },
    chooseContract: (key: string) => { setPicked({ ...picked, contract: key }); },
    chooseItemTemplate: (key: string) => { setPicked({ ...picked, itemTemplate: key }); },
  };
};

/** One choice among a catalog's entries; nothing where the catalog leaves none. */
const Pick = ({ label, about, all, value, onPick }: Readonly<{ label: string; about?: string; all: readonly { key: string; title: string }[]; value: string; onPick: (key: string) => void }>) =>
  all.length > 1 && <Select label={label} description={about} data={choices(all)} value={value} onChange={(key) => { if (key !== null) onPick(key); }} allowDeselect={false} />;

/** What the chosen profile settles before the plan is there: the skills it brings and what the plan room will not ask, or that it sets nothing on the plan. */
const ProfileBrings = ({ profile: { forPlan, skills, brainstorming, evidence, review } }: Readonly<{ profile: PlanProfile }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const format = useFormat();
  const answered = Object.entries({ brainstorming, evidence, review }).flatMap(([asked, answer]) => (answer === null ? [] : [t(`new.brings.${asked as "brainstorming" | "evidence" | "review"}`)]));
  if (!forPlan) return <Text size="sm" data-testid="profile-shift-only">{t("new.brings.shiftOnly")}</Text>;
  return (
    <>
      {skills.length > 0 && <Text size="xs" c="dimmed" data-testid="profile-skills">{t("new.brings.skills", { skills: format.names(skills.map(({ key }) => key)) })}</Text>}
      {answered.length > 0 && <Text size="xs" c="dimmed" data-testid="profile-answers">{t("new.brings.answers", { answers: format.names(answered) })}</Text>}
    </>
  );
};

/**
 * Begins a plan. The person picks one of the ways: talking it through with an agent, writing it by hand from a name, or
 * letting an agent find the work. The window then asks only what that way needs, beside what its shift may do. What was
 * filled in stays when another way is looked at.
 */
export const NewPlanDialog = ({ projectId, onClose, contracts, items, profiles = [], onReadAgain, onStart, onFind, onCreated, busy, failure }: Readonly<{
  projectId: string;
  onClose: () => void;
  contracts: readonly PlanTemplate[];
  items: readonly PlanTemplate[];
  profiles?: readonly PlanProfile[];
  /** Reads the catalogs again; given when they could not be read, so there is nothing to pick from. */
  onReadAgain?: (() => void) | undefined;
  /** Plan with an agent and the chosen skills; the picks are null when every catalog has one entry, so there was nothing to pick. */
  onStart: (picks: PlanPicks | null, skills: readonly SkillRef[]) => void;
  /** Have an agent find the work. */
  onFind: (request: FindRequest) => void;
  /** The plan written by hand is there, with no items yet. */
  onCreated: (planKey: string) => void;
  busy: boolean;
  /** Why the agent's conversation did not start. */
  failure: string | null;
}>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const [way, setWay] = useState<Way>(WAYS.agent);
  /** The way whose conversation was asked for last, which `busy` and `failure` speak of. */
  const [asked, setAsked] = useState<Way | null>(null);
  const [skills, setSkills] = useState<readonly SkillRef[]>([]);
  const [importing, setImporting] = useState(false);
  const [name, setName] = useState("");
  const [finding, setFinding] = useState(NOTHING_SOUGHT);
  const { profile, chosen, contract, itemTemplate, picks, missing, chooseProfile, chooseContract, chooseItemTemplate } = usePicks(contracts, items, profiles);
  const creating = useActionClick(PLAN_ACTIONS.create, (made) => { if (isRecord(made)) onCreated(String(made.planKey)); });
  const taken = useNameTaken(projectId, name) && !creating.underway;
  const request = requestOf(finding, picks?.profile ?? null, skills);
  const begin: Readonly<Record<Way, { readonly ready: boolean; readonly go: () => void }>> = {
    agent: { ready: true, go: () => { onStart(picks, skills); } },
    hand: { ready: name.trim() !== "" && !taken, go: () => { creating.send({ projectId, name: name.trim(), ...picks, ...(skills.length === 0 ? {} : { skills }) }); } },
    find: { ready: request !== null, go: () => { if (request !== null) onFind(request); } },
  };
  const isByHand = way === WAYS.hand;
  const isAsked = asked === way;
  const asksFailure = isAsked ? failure : null;
  const problem = isByHand ? creating.problem : asksFailure;
  const submit = () => {
    if (!begin[way].ready) return;
    setAsked(way);
    begin[way].go();
  };
  const Icon = ICONS[way];
  return (
    <Dialog opened onClose={onClose} title={t("new.choose.title")} radius="lg" size={WIDTH}>
      <form data-testid="new-plan-dialog" onSubmit={(event) => { event.preventDefault(); submit(); }}>
        <Stack gap="lg">
          <WayCards way={way} onWay={setWay} />
          <SimpleGrid type="container" cols={ASKED_BESIDE} spacing="lg">
            <Stack gap="md">
              {isByHand && <TextInput label={t("new.hand.name")} value={name} onChange={(event) => { setName(event.currentTarget.value); }} error={taken ? t("pick.taken") : undefined} required dir="auto" />}
              {way === WAYS.find && <FindFields projectId={projectId} finding={finding} onFinding={setFinding} />}
              {onReadAgain !== undefined && <StateView state={{ kind: "failed", message: t("new.choose.unread"), onRetry: onReadAgain }} />}
              {/* A shift an agent puts together has no plan to take a contract and an item template. */}
              {way !== WAYS.find && (
                <>
                  <Pick label={t("new.choose.contract")} all={contracts} value={contract} onPick={chooseContract} />
                  <Pick label={t("new.choose.items")} all={items} value={itemTemplate} onPick={chooseItemTemplate} />
                  {missing && (
                    <Alert color="orange" variant="light" data-testid="template-missing">
                      {t("new.choose.missing")}
                    </Alert>
                  )}
                </>
              )}
              <ChosenSkills title={t("new.skills.ask")} about={t("new.skills.about")} skills={skills} busy={busy} onSkills={setSkills} onImport={() => { setImporting(true); }} />
            </Stack>
            <Stack gap="md">
              <Pick label={t("new.choose.profile")} about={t("new.choose.profileAbout")} all={profiles} value={profile} onPick={chooseProfile} />
              {chosen !== undefined && <ProfileBrings profile={chosen} />}
              {profiles.length > 1 && <TeammatesLack projectId={projectId} profile={profile} />}
              <div className={styles.may}>
                <PermissionsNote projectId={projectId} place={PROJECT_SETTINGS} {...(profiles.length < 2 ? {} : { asked: { profile } })} />
              </div>
            </Stack>
          </SimpleGrid>
          <DialogFooter note={problem !== null && <StateView state={{ kind: "failed", message: problem }} />}>
            <Button type="submit" leftSection={<Icon size={16} aria-hidden />} loading={isByHand ? creating.pending : busy && isAsked} disabled={!begin[way].ready}>
              {t(`new.${way}.go`)}
            </Button>
          </DialogFooter>
        </Stack>
      </form>
      <ImportSkillDialog opened={importing} onClose={() => { setImporting(false); }} onImported={(skill) => { setSkills((now) => withSkill(now, skill)); }} />
    </Dialog>
  );
};
