import type { VerifiedAction, VerifyResponse } from "@contracts/attestation";
import { VERIFICATIONS } from "@contracts/attestation";
import { NAMESPACES } from "@core/constants";
import { Alert, Badge, Group, Loader, Select, Stack, Text, Title } from "@mantine/core";
import { useSettingsTrail } from "@shared/more-pages";
import { projectChoices, useProjectNames } from "@shared/project-names";
import { PROJECTS_LIST_PATH } from "@shared/project-tabs";
import { readyProjects, useProjects } from "@shared/projects/use-projects";
import type { ListFilters } from "@shared/table/active-filters";
import { ActiveFilters } from "@shared/table/ActiveFilters";
import { FilterPopover, ShapeTools } from "@shared/table/TableTools";
import { IN_POPOVER } from "@shared/ui/in-popover";
import { InPageBar, PageAction, PageHeading } from "@shared/ui/PageActions";
import { PathText } from "@shared/ui/PathText";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { IconInfoCircle, IconRefresh } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";
import { useAddressParams } from "@shared/hooks/use-address-params";
import { ActionCard } from "./ActionCard";
import { countsOf, useVerification, VERIFICATION_COLOURS } from "@shared/attestation/verification";
import { useAlerts, useKeys } from "./api";
import { DisputeForm } from "./DisputeForm";
import { KeysSection } from "./KeysSection";
import { PROJECT_PARAM } from "./paths";
import { useAttestationActions } from "./use-attestation-actions";
import { byRecord } from "./verification";

/** What no signature proves, shown wherever verification is: never completeness, never every revocation. */
const VerificationLimits = () => {
  const { t } = useTranslation(NAMESPACES.attestation);
  return (
    <Alert variant="light" color="blue" icon={<IconInfoCircle size={16} />} data-testid="verification-limits">
      <Text size="sm">{t("limits")}</Text>
    </Alert>
  );
};

/** How many actions each classification holds, each named, so nothing reads as all verified by omission; with no action there is nothing to count. */
const Summary = ({ actions }: Readonly<{ actions: readonly VerifiedAction[] }>) => {
  const { t } = useTranslation(NAMESPACES.attestation);
  const counts = countsOf(actions);
  if (actions.length === 0) return null;
  return (
    <Group gap="xs" wrap="wrap" data-testid="verification-summary">
      {VERIFICATIONS.map((verification) => (
        <Badge key={verification} variant="outline" color={VERIFICATION_COLOURS[verification]} data-verification={verification} data-count={counts[verification]}>
          {t(`verifications.${verification}.name`)} · {counts[verification]}
        </Badge>
      ))}
    </Group>
  );
};

const Alerts = ({ projectId, others, onDispute }: Readonly<{ projectId: string; others: readonly VerifiedAction[]; onDispute: (action: VerifiedAction) => void }>) => {
  const { t } = useTranslation(NAMESPACES.attestation);
  const alerts = useAlerts(projectId);
  const list = alerts.data?.actions;
  return (
    <Section title={t("alerts.label")}>
      <Stack gap="sm" data-testid="alerts">
        <Text size="sm">{t("alerts.intro")}</Text>
        <QueryState isPending={alerts.isPending} error={alerts.error} hasData={list !== undefined} onRetry={() => void alerts.refetch()}>
          {list !== undefined && (list.length === 0 ? <Text size="sm" c="dimmed">{t("alerts.empty")}</Text> : list.map((action) => <ActionCard key={action.payload.actionId} action={action} others={others} onDispute={onDispute} />))}
        </QueryState>
      </Stack>
    </Section>
  );
};

const Records = ({ verification, onDispute }: Readonly<{ verification: VerifyResponse; onDispute: (action: VerifiedAction) => void }>) => {
  const { t } = useTranslation(NAMESPACES.attestation);
  const records = byRecord(verification.actions);
  return (
    <Section title={t("records.label")}>
      <Stack gap="md">
        <Summary actions={verification.actions} />
        {records.length === 0 ? (
          <Text size="sm" c="dimmed">
            {t("records.empty")}
          </Text>
        ) : (
          records.map((record) => (
            <Stack key={record.target} gap="xs" data-testid="record" data-target={record.target}>
              <PathText path={record.target} size="sm" fw={600} />
              {record.actions.map((action) => <ActionCard key={action.payload.actionId} action={action} others={record.actions} onDispute={onDispute} />)}
            </Stack>
          ))
        )}
      </Stack>
    </Section>
  );
};

const MissingHistory = ({ missing }: Readonly<{ missing: readonly string[] }>) => {
  const { t } = useTranslation(NAMESPACES.attestation);
  return (
    <Section title={t("missing.label")}>
      <Stack gap={4} data-testid="missing-history">
        <Text size="sm">{t("missing.intro")}</Text>
        {missing.map((entry) => (
          <Text key={entry} size="xs" ff="monospace" style={{ overflowWrap: "anywhere" }}>
            <bdi dir="ltr">{entry}</bdi>
          </Text>
        ))}
      </Stack>
    </Section>
  );
};

/** One project's signed actions, the claims in the person's name, and the keys. */
const ProjectAttestation = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.attestation);
  const { t: tCommon } = useTranslation();
  const verification = useVerification(projectId);
  const alerts = useAlerts(projectId);
  const keys = useKeys(projectId);
  const [disputing, setDisputing] = useState<VerifiedAction | null>(null);
  useAttestationActions(projectId, verification.data, alerts.data, keys.data);
  const data = verification.data;
  const unused = data?.actions.length === 0 && data.missingHistory.length === 0 && alerts.data?.actions.length === 0 && keys.data?.keys.length === 0;
  if (verification.isPending || alerts.isPending || keys.isPending) return <StateView state={{ kind: "loading" }} />;
  if (unused) return <KeysSection projectId={projectId} first />;
  return (
    <Stack gap="lg">
      <PageAction
        label={t("checkAgain")}
        icon={<IconRefresh size={16} />}
        disabled={verification.isFetching}
        onClick={() => { void Promise.all([verification.refetch(), alerts.refetch(), keys.refetch()]); }}
      />
      <Group justify="space-between" wrap="wrap">
        <VerificationLimits />
        {verification.isFetching && <Loader size="xs" role="status" aria-label={tCommon("states.loading")} />}
      </Group>
      <Alerts projectId={projectId} others={data?.actions ?? []} onDispute={setDisputing} />
      <QueryState isPending={verification.isPending} error={verification.error} hasData={data !== undefined} onRetry={() => void verification.refetch()}>
        {data !== undefined && (
          <>
            {data.missingHistory.length > 0 && <MissingHistory missing={data.missingHistory} />}
            <Records verification={data} onDispute={setDisputing} />
          </>
        )}
      </QueryState>
      <KeysSection projectId={projectId} />
      <DisputeForm projectId={projectId} action={disputing} onClose={() => { setDisputing(null); }} />
    </Stack>
  );
};

/**
 * Who did what across the person's projects, checked on open: every action classified, the claims
 * in the person's name that do not verify, and the keys, which only the person changes.
 */
export const AttestationPage = () => {
  const { t } = useTranslation(NAMESPACES.attestation);
  const trail = useSettingsTrail("attestation");
  const navigate = useNavigate();
  const projects = useProjects();
  const names = useProjectNames();
  const [params, setParams] = useAddressParams();
  const ready = readyProjects(projects.data);
  const asked = params.get(PROJECT_PARAM);
  const projectId = ready.find((project) => project.id === asked)?.id ?? ready[0]?.id;
  const choose = (id: string | null) => {
    if (id === null) return;
    setParams((current) => {
      const next = new URLSearchParams(current);
      next.set(PROJECT_PARAM, id);
      return next;
    }, { replace: true });
  };
  const projectName = projectId === undefined ? "" : (names.get(projectId) ?? ready.find((project) => project.id === projectId)?.name ?? "");
  const first = ready[0]?.id;
  // The page always shows one project, so the choice has no way off; Clear goes back to the one it starts with.
  const filters: ListFilters = {
    active: [{ id: PROJECT_PARAM, name: t("project"), value: projectName }],
    clear: first === undefined || projectId === first ? undefined : () => { choose(first); },
  };
  return (
    <Stack gap="lg">
      <PageHeading name={t("title")} trail={trail} />
      <Text size="sm">{t("intro")}</Text>
      <QueryState isPending={projects.isPending} error={projects.error} hasData={projects.data !== undefined} onRetry={() => void projects.refetch()}>
        {projectId === undefined ? (
          <StateView state={{ kind: "empty", message: t("noProjects"), action: { label: t("openProjects"), onClick: () => { void navigate(PROJECTS_LIST_PATH); } } }} />
        ) : (
          <Stack gap="lg">
            {ready.length > 1 && (
              <InPageBar slot="tools">
                <ShapeTools>
                  <FilterPopover filters={filters}>
                    <Select label={t("project")} data={projectChoices(ready, names)} value={projectId} onChange={choose} allowDeselect={false} w={260} comboboxProps={IN_POPOVER} />
                  </FilterPopover>
                </ShapeTools>
              </InPageBar>
            )}
            {/* Which project it is stays in sight while its choice is put away. */}
            {ready.length > 1 ? (
              <ActiveFilters filters={filters} />
            ) : (
              <Title order={2} size="h4" dir="auto">
                {projectName}
              </Title>
            )}
            <ProjectAttestation key={projectId} projectId={projectId} />
          </Stack>
        )}
      </QueryState>
    </Stack>
  );
};
