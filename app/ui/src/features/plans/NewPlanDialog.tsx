import type { AgentInfo } from "@contracts/agents";
import type { PlanProfile, PlanTemplate } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Alert, Button, Group, NumberInput, Paper, SegmentedControl, Select, Stack, Text, TextInput } from "@mantine/core";
import { isRecord } from "@shared/catalog/arguments";
import { useActionClick } from "@shared/catalog/use-action-click";
import { TeammatesLack } from "@shared/catalogs/TeammatesLack";
import { PLAIN_PLANNING, type Planning, withSkill } from "@shared/planning/planning";
import { PlanningFields } from "@shared/planning/PlanningFields";
import { useNameTaken } from "@shared/plans/use-plans";
import { PermissionsNote } from "@shared/settings/PermissionsNote";
import { PROJECT_SETTINGS } from "@shared/settings/rules";
import { ImportSkillDialog } from "@shared/skills/ImportSkillDialog";
import { Dialog } from "@shared/ui/Dialog";
import { StateView } from "@shared/ui/StateView";
import { IconMessages, IconSparkles } from "@tabler/icons-react";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { PLAN_ACTIONS } from "./action-keys";

/** What a new plan takes, by catalog key; the profile only when it is not the one in use. */
export interface PlanPicks {
  readonly contract: string;
  readonly itemTemplate: string;
  readonly profile: string | null;
}

/** What an agent may look for on its own: anything that improves the project, or its quality alone. */
const SOUGHT = { anything: "anything", quality: "quality" } as const;

/** The work an agent is to find, and the hours it is for. */
export interface FindRequest {
  readonly sought: keyof typeof SOUGHT;
  readonly hours: number;
}

/** The fewest hours an agent can look for work and do it. */
const FEWEST_HOURS = 1;

/** The key of the entry in use, the one offered first; empty when the catalog holds none. */
const inUse = (all: readonly { key: string; inUse: boolean }[]): string => (all.find((entry) => entry.inUse) ?? all[0])?.key ?? "";

/** `wanted` when the catalog holds it, else `fallback`. */
const held = (all: readonly PlanTemplate[], wanted: string | null, fallback: string): string =>
  wanted !== null && all.some((entry) => entry.key === wanted) ? wanted : fallback;

/** One way to begin a plan: what it is, and the button that takes it. */
const Way = ({ title, about, children }: Readonly<{ title: string; about: string; children: ReactNode }>) => (
  <Paper withBorder radius="md" p="md">
    <Stack gap="sm">
      <Stack gap={2}>
        <Text fw={600}>{title}</Text>
        <Text size="sm" c="dimmed">
          {about}
        </Text>
      </Stack>
      {children}
    </Stack>
  </Paper>
);

/** The way that leaves the choice of work to an agent: what it looks for, and for how many hours. */
const FindWay = ({ about, busy, failure, onFind }: Readonly<{ about: string; busy: boolean; failure: string | null; onFind: (request: FindRequest) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const [sought, setSought] = useState<FindRequest["sought"]>(SOUGHT.anything);
  const [hours, setHours] = useState<number | null>(null);
  const isForHours = hours !== null && hours >= FEWEST_HOURS;
  return (
    <Way title={t("new.find.title")} about={about}>
      <form onSubmit={(event) => { event.preventDefault(); if (isForHours) onFind({ sought, hours }); }}>
        <Stack gap="sm">
          <SegmentedControl
            aria-label={t("new.find.sought")}
            value={sought}
            onChange={setSought}
            data={Object.values(SOUGHT).map((value) => ({ value, label: t(`new.find.${value}`) }))}
          />
          {failure !== null && <StateView state={{ kind: "failed", message: failure }} />}
          <Group align="flex-end" gap="xs">
            <NumberInput style={{ flex: 1 }} label={t("new.find.hours")} required value={hours ?? ""} onChange={(value) => { setHours(typeof value === "number" ? value : null); }} min={FEWEST_HOURS} allowDecimal={false} allowNegative={false} />
            <Button type="submit" variant="light" leftSection={<IconSparkles size={16} />} loading={busy} disabled={!isForHours}>
              {t("new.find.go")}
            </Button>
          </Group>
        </Stack>
      </form>
    </Way>
  );
};

/** The way that talks the plan through with an agent, and how that conversation is worked. */
const AgentWay = ({ agent, busy, failure, onStart }: Readonly<{ agent: AgentInfo | null; busy: boolean; failure: string | null; onStart: (planning: Planning) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const [planning, setPlanning] = useState<Planning>(PLAIN_PLANNING);
  const [importing, setImporting] = useState(false);
  const planMode = planning.planMode && agent?.capabilities.chatPlanMode === true;
  return (
    <Way title={t("new.agent.title")} about={t("new.agent.about")}>
      <PlanningFields
        planning={{ ...planning, planMode }}
        agent={agent}
        busy={busy}
        onPlanMode={(on) => { setPlanning({ ...planning, planMode: on }); }}
        onSkills={(skills) => { setPlanning({ ...planning, skills }); }}
        onImport={() => { setImporting(true); }}
      />
      <ImportSkillDialog opened={importing} onClose={() => { setImporting(false); }} onImported={(skill) => { setPlanning((now) => ({ ...now, skills: withSkill(now.skills, skill, true) })); }} />
      {failure !== null && <StateView state={{ kind: "failed", message: failure }} />}
      <Group justify="flex-end">
        <Button leftSection={<IconMessages size={16} />} loading={busy} onClick={() => { onStart({ ...planning, planMode }); }}>
          {t("new.agent.go")}
        </Button>
      </Group>
    </Way>
  );
};

/**
 * The ways to begin: talking a plan through with an agent, writing it by hand from a name, or
 * letting an agent find the work. A plan starts from the profile, plan contract and plan item
 * template in use; a catalog with more than one entry offers the others. Choosing a profile chooses
 * the contract and item template it picks, which can still be changed.
 */
export const NewPlanDialog = ({ projectId, onClose, contracts, items, profiles = [], agent, onReadAgain, onStart, onFind, onCreated, busy, failure }: Readonly<{
  projectId: string;
  onClose: () => void;
  contracts: readonly PlanTemplate[];
  items: readonly PlanTemplate[];
  profiles?: readonly PlanProfile[];
  /** The agent a conversation would start on; null while none is known. */
  agent: AgentInfo | null;
  /** Reads the catalogs again; given when they could not be read, so there is nothing to pick from. */
  onReadAgain?: (() => void) | undefined;
  /** Plan with an agent, the way the person chose; the picks are null when every catalog has one entry, so there was nothing to pick. */
  onStart: (picks: PlanPicks | null, planning: Planning) => void;
  /** Have an agent find the work. */
  onFind: (request: FindRequest) => void;
  /** The plan written by hand is there, with no items yet. */
  onCreated: (planKey: string) => void;
  busy: boolean;
  /** Why the agent's conversation did not start. */
  failure: string | null;
}>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const [name, setName] = useState("");
  /** Whether the conversation asked for is the one that finds the work. */
  const [finding, setFinding] = useState(false);
  const creating = useActionClick(PLAN_ACTIONS.create, (made) => { if (isRecord(made)) onCreated(String(made.planKey)); });
  const taken = useNameTaken(projectId, name) && !creating.pending;
  const projectProfile = inUse(profiles);
  const firstProfile = profiles.find((entry) => entry.key === projectProfile);
  // What the person picked; until then, what the catalogs have in use, which may be read after the window opened.
  const [picked, setPicked] = useState<{ readonly profile?: string; readonly contract?: string; readonly itemTemplate?: string }>({});
  const profile = picked.profile ?? projectProfile;
  const contract = picked.contract ?? held(contracts, firstProfile?.contract ?? null, inUse(contracts));
  const itemTemplate = picked.itemTemplate ?? held(items, firstProfile?.itemTemplate ?? null, inUse(items));
  const choices = (all: readonly { key: string; title: string }[]) => all.map((entry) => ({ value: entry.key, label: entry.title }));
  const chooseProfile = (key: string) => {
    const next = profiles.find((entry) => entry.key === key);
    setPicked({ profile: key, contract: held(contracts, next?.contract ?? null, inUse(contracts)), itemTemplate: held(items, next?.itemTemplate ?? null, inUse(items)) });
  };
  const chosen = profiles.find((entry) => entry.key === profile);
  const lacks = (all: readonly PlanTemplate[], wanted: string | null | undefined) => wanted != null && !all.some((entry) => entry.key === wanted);
  const missing = lacks(contracts, chosen?.contract) || lacks(items, chosen?.itemTemplate);
  const asks = contracts.length > 1 || items.length > 1 || profiles.length > 1;
  const picks = asks ? { contract, itemTemplate, profile: profile === projectProfile ? null : profile } : null;
  const create = () => { creating.send({ projectId, name: name.trim(), ...(picks === null ? {} : { ...picks, profile: picks.profile ?? "" }) }); };
  return (
    <Dialog opened onClose={onClose} title={t("new.choose.title")} radius="lg">
      <Stack gap="md" data-testid="new-plan-dialog">
        {onReadAgain !== undefined && <StateView state={{ kind: "failed", message: t("new.choose.unread"), onRetry: onReadAgain }} />}
        {profiles.length > 1 && (
          <>
            <Select label={t("new.choose.profile")} data={choices(profiles)} value={profile} onChange={(value) => { if (value !== null) chooseProfile(value); }} allowDeselect={false} />
            <PermissionsNote projectId={projectId} place={PROJECT_SETTINGS} asked={{ profile }} />
            <TeammatesLack projectId={projectId} profile={profile} />
          </>
        )}
        {contracts.length > 1 && (
          <Select label={t("new.choose.contract")} data={choices(contracts)} value={contract} onChange={(value) => { if (value !== null) setPicked({ ...picked, contract: value }); }} allowDeselect={false} />
        )}
        {items.length > 1 && (
          <Select label={t("new.choose.items")} data={choices(items)} value={itemTemplate} onChange={(value) => { if (value !== null) setPicked({ ...picked, itemTemplate: value }); }} allowDeselect={false} />
        )}
        {missing && (
          <Alert color="orange" variant="light" data-testid="template-missing">
            {t("new.choose.missing")}
          </Alert>
        )}
        <AgentWay agent={agent} busy={busy && !finding} failure={finding ? null : failure} onStart={(planning) => { setFinding(false); onStart(picks, planning); }} />
        <Way title={t("new.hand.title")} about={t("new.hand.about")}>
          <form onSubmit={(event) => { event.preventDefault(); if (name.trim() !== "" && !taken) create(); }}>
            <Stack gap="sm">
              <TextInput label={t("new.hand.name")} value={name} onChange={(event) => { setName(event.currentTarget.value); }} error={taken ? t("pick.taken") : undefined} required dir="auto" data-autofocus />
              <Group justify="flex-end">
                <Button type="submit" variant="light" loading={creating.pending} disabled={name.trim() === "" || taken}>
                  {t("new.hand.go")}
                </Button>
              </Group>
            </Stack>
          </form>
          {creating.problem !== null && <StateView state={{ kind: "failed", message: creating.problem }} />}
        </Way>
        <FindWay
          about={asks ? `${t("new.find.about")} ${t("new.find.ownProfile")}` : t("new.find.about")}
          busy={busy && finding}
          failure={finding ? failure : null}
          onFind={(request) => { setFinding(true); onFind(request); }}
        />
      </Stack>
    </Dialog>
  );
};
