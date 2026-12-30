import type { Verification, VerifiedAction } from "@contracts/attestation";
import { NAMESPACES } from "@core/constants";
import { Alert, Badge, Button, Code, Group, Paper, Stack, Text, Tooltip } from "@mantine/core";
import { useActionName } from "@shared/attestation/action-names";
import { useFormat } from "@shared/format";
import surfaces from "@shared/ui/surfaces.module.css";
import { useWho } from "@shared/who";
import { IconAlertTriangle, IconFlag, IconSearch } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { VERIFICATION_COLOURS } from "@shared/attestation/verification";
import { useSignerNames } from "./key-names";

/** What verification found, by name and colour, with what it means on hover. */
const VerificationBadge = ({ verification }: Readonly<{ verification: Verification }>) => {
  const { t } = useTranslation(NAMESPACES.attestation);
  return (
    <Tooltip label={t(`verifications.${verification}.hint`)} multiline maw={360} withArrow>
      <Badge variant="light" color={VERIFICATION_COLOURS[verification]} data-testid="verification" data-verification={verification}>
        {t(`verifications.${verification}.name`)}
      </Badge>
    </Tooltip>
  );
};

/** Who signed and under which delegation: the person, or an agent for them. An unsigned action only names them. */
const SignedBy = ({ action }: Readonly<{ action: VerifiedAction }>) => {
  const { t } = useTranslation(NAMESPACES.attestation);
  const who = useWho();
  const names = useSignerNames();
  const { payload } = action;
  const person = who({ by: payload.actor, computer: action.computer });
  return (
    <Stack gap={2} data-testid="signed-by">
      <Text size="xs" fw={600}>
        {action.verification === "unsigned" ? t("action.namedAs") : t("action.signedBy")}
      </Text>
      {payload.agent !== null && <Text size="xs">{names.agent(payload.agent)}</Text>}
      <Text size="xs">{payload.agent === null ? t("action.actor", { actor: person, role: t(`roles.${payload.role}`) }) : t("action.forPerson", { person })}</Text>
      <Text size="xs" c="dimmed">
        {payload.keyId === null ? t("action.noKey") : <bdi>{t("action.key", { keyId: payload.keyId })}</bdi>}
      </Text>
      {payload.character !== null && <Text size="xs">{t("action.character", { name: payload.character.name, controlledBy: payload.character.controlledBy })}</Text>}
      {payload.delegation !== null && <Text size="xs">{names.delegation(payload.delegation)}</Text>}
    </Stack>
  );
};

/** Where the line came from in Git, kept apart from who signed: the committer need not be the signer. */
const IntroducedBy = ({ action }: Readonly<{ action: VerifiedAction }>) => {
  const { t } = useTranslation(NAMESPACES.attestation);
  const { introduced } = action;
  return (
    <Stack gap={2} data-testid="introduced-by">
      <Text size="xs" fw={600}>
        {t("action.introducedBy")}
      </Text>
      {introduced === null ? (
        <Text size="xs" c="dimmed">
          {t("action.notIntroduced")}
        </Text>
      ) : (
        <>
          <Text size="xs">{t("action.introduced", { commit: introduced.commit, author: introduced.author })}</Text>
          {introduced.pullRequest !== null && <Text size="xs">{t("action.pullRequest", { pullRequest: introduced.pullRequest })}</Text>}
          <Text size="xs" c="dimmed">
            {t("action.introducedApart")}
          </Text>
        </>
      )}
    </Stack>
  );
};

/**
 * One action as verification sees it: its classification and why, who signed it, where Git says it
 * came from, any approval among `others` it conflicts with, and on inspection the exact payload the
 * signature covers.
 */
export const ActionCard = ({ action, others, onDispute }: Readonly<{ action: VerifiedAction; others: readonly VerifiedAction[]; onDispute?: (action: VerifiedAction) => void }>) => {
  const { t } = useTranslation(NAMESPACES.attestation);
  const format = useFormat();
  const nameOf = useActionName();
  const who = useWho();
  const [inspecting, setInspecting] = useState(false);
  const { payload } = action;
  const outcome = t("action.outcome", { action: nameOf(payload.action), outcome: payload.outcome });
  /** Another approval by who gave it and what it says; one this copy does not list by its id. */
  const approval = (actionId: string): string => {
    const other = others.find((each) => each.payload.actionId === actionId);
    return other === undefined ? actionId : t("action.outcome", { action: who({ by: other.payload.actor, computer: other.computer }), outcome: other.payload.outcome });
  };
  return (
    <Paper p="sm" radius="md" className={surfaces.solid} data-testid="attested-action" data-action={payload.actionId} data-verification={action.verification}>
      <Stack gap={6}>
        <Group gap="xs" wrap="wrap">
          <VerificationBadge verification={action.verification} />
          <Text size="sm" fw={600}>
            {outcome}
          </Text>
          {payload.at !== "" && (
            <Text size="xs" c="dimmed">
              {t("action.at", { at: format.dateTime(payload.at) })}
            </Text>
          )}
        </Group>
        <Text size="xs">{t("action.reason", { reason: action.reason })}</Text>
        {action.uncertainTiming && (
          <Alert variant="light" color="orange" icon={<IconAlertTriangle size={16} />} p="xs" data-testid="uncertain-timing">
            <Text size="xs">{t("action.uncertainTiming")}</Text>
          </Alert>
        )}
        {action.required && action.verification !== "verified" && (
          <Alert variant="light" color="red" icon={<IconAlertTriangle size={16} />} p="xs" data-testid="required-unverified">
            <Text size="xs">{t("action.required")}</Text>
          </Alert>
        )}
        {action.authority !== null && !action.authority.held && (
          <Alert variant="light" color="orange" icon={<IconAlertTriangle size={16} />} p="xs" data-testid="authority-not-held">
            <Text size="xs">{t("action.authorityNotHeld", { reason: action.authority.reason })}</Text>
          </Alert>
        )}
        {action.conflicts.length > 0 && (
          <Alert variant="light" color="red" icon={<IconAlertTriangle size={16} />} p="xs" data-testid="conflicts">
            <Text size="xs">{t("action.conflicts", { list: format.names(action.conflicts.map(approval)) })}</Text>
          </Alert>
        )}
        <Group gap="xl" align="flex-start" wrap="wrap">
          <SignedBy action={action} />
          <IntroducedBy action={action} />
        </Group>
        <Group gap="xs">
          <Button size="compact-xs" variant="light" leftSection={<IconSearch size={14} />} aria-expanded={inspecting} onClick={() => { setInspecting((open) => !open); }}>
            {inspecting ? t("action.hide") : t("action.inspect")}
          </Button>
          {onDispute !== undefined && (
            <Button size="compact-xs" variant="subtle" color="red" leftSection={<IconFlag size={14} />} aria-label={t("action.disputeOf", { name: outcome })} onClick={() => { onDispute(action); }}>
              {t("action.dispute")}
            </Button>
          )}
        </Group>
        {inspecting && (
          <Stack gap={4} data-testid="inspection">
            <Text size="xs" style={{ overflowWrap: "anywhere" }}>{t("action.targets", { list: format.names(payload.targets) })}</Text>
            <Text size="xs" style={{ overflowWrap: "anywhere" }}>{t("action.revision", { revision: payload.revision })}</Text>
            <Text size="xs" fw={600}>
              {t("action.payload")}
            </Text>
            <Code block dir="ltr" data-testid="payload">
              {JSON.stringify(payload, null, 2)}
            </Code>
          </Stack>
        )}
      </Stack>
    </Paper>
  );
};
