import type { PlanProfile, PlanTemplate } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Alert, Button, Group, NumberInput, Paper, SegmentedControl, Select, Stack, Text, TextInput } from "@mantine/core";
import { isRecord } from "@shared/catalog/arguments";
import { useActionClick } from "@shared/catalog/use-action-click";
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
  return (
    <Way title={t("new.find.title")} about={about}>
      <form onSubmit={(event) => { event.preventDefault(); if (hours !== null) onFind({ sought, hours }); }}>
        <Stack gap="sm">
          <SegmentedControl
            aria-label={t("new.find.sought")}
            value={sought}
            onChange={setSought}
            data={Object.values(SOUGHT).map((value) => ({ value, label: t(`new.find.${value}`) }))}
          />
          {failure !== null && <StateView state={{ kind: "failed", message: failure }} />}
          <Group align="flex-end" gap="xs">
            <NumberInput style={{ flex: 1 }} label={t("new.find.hours")} value={hours ?? ""} onChange={(value) => { setHours(typeof value === "number" ? value : null); }} min={1} allowDecimal={false} allowNegative={false} />
            <Button type="submit" variant="light" leftSection={<IconSparkles size={16} />} loading={busy} disabled={hours === null}>
              {t("new.find.go")}
            </Button>
          </Group>
        </Stack>
      </form>
    </Way>
  );
};

/**
 * The ways to begin: talking a plan through with an agent, writing it by hand from a name, or
 * letting an agent find the work. A plan starts from the profile, plan contract and plan item
 * template in use; a catalog with more than one entry offers the others. Choosing a profile chooses
 * the contract and item template it picks, which can still be changed.
 */
export const NewPlanDialog = ({ projectId, onClose, contracts, items, profiles = [], onStart, onFind, onCreated, busy, failure }: Readonly<{
  projectId: string;
  onClose: () => void;
  contracts: readonly PlanTemplate[];
  items: readonly PlanTemplate[];
  profiles?: readonly PlanProfile[];
  /** Plan with an agent; null when every catalog has one entry, so there was nothing to pick. */
  onStart: (picks: PlanPicks | null) => void;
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
  const projectProfile = inUse(profiles);
  const firstProfile = profiles.find((entry) => entry.key === projectProfile);
  const [profile, setProfile] = useState(projectProfile);
  const [contract, setContract] = useState(() => held(contracts, firstProfile?.contract ?? null, inUse(contracts)));
  const [itemTemplate, setItemTemplate] = useState(() => held(items, firstProfile?.itemTemplate ?? null, inUse(items)));
  const choices = (all: readonly { key: string; title: string }[]) => all.map((entry) => ({ value: entry.key, label: entry.title }));
  const chooseProfile = (key: string) => {
    setProfile(key);
    const picked = profiles.find((entry) => entry.key === key);
    setContract((now) => held(contracts, picked?.contract ?? null, now));
    setItemTemplate((now) => held(items, picked?.itemTemplate ?? null, now));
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
        {profiles.length > 1 && (
          <Select label={t("new.choose.profile")} data={choices(profiles)} value={profile} onChange={(value) => { chooseProfile(value ?? projectProfile); }} allowDeselect={false} />
        )}
        {contracts.length > 1 && (
          <Select label={t("new.choose.contract")} data={choices(contracts)} value={contract} onChange={(value) => { setContract(value ?? inUse(contracts)); }} allowDeselect={false} />
        )}
        {items.length > 1 && (
          <Select label={t("new.choose.items")} data={choices(items)} value={itemTemplate} onChange={(value) => { setItemTemplate(value ?? inUse(items)); }} allowDeselect={false} />
        )}
        {missing && (
          <Alert color="orange" variant="light" data-testid="template-missing">
            {t("new.choose.missing")}
          </Alert>
        )}
        <Way title={t("new.agent.title")} about={t("new.agent.about")}>
          {failure !== null && !finding && <StateView state={{ kind: "failed", message: failure }} />}
          <Group justify="flex-end">
            <Button leftSection={<IconMessages size={16} />} loading={busy && !finding} onClick={() => { setFinding(false); onStart(picks); }}>
              {t("new.agent.go")}
            </Button>
          </Group>
        </Way>
        <Way title={t("new.hand.title")} about={t("new.hand.about")}>
          <form onSubmit={(event) => { event.preventDefault(); if (name.trim() !== "") create(); }}>
            <Group align="flex-end" gap="xs">
              <TextInput style={{ flex: 1 }} label={t("new.hand.name")} value={name} onChange={(event) => { setName(event.currentTarget.value); }} dir="auto" />
              <Button type="submit" variant="light" loading={creating.pending} disabled={name.trim() === ""}>
                {t("new.hand.go")}
              </Button>
            </Group>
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
