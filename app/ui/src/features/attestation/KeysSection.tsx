import type { KeyChange, RosterKey } from "@contracts/attestation";
import { NAMESPACES } from "@core/constants";
import { Badge, Button, Code, Group, Paper, Stack, Text } from "@mantine/core";
import { useActionName } from "@shared/attestation/action-names";
import { Dialog } from "@shared/ui/Dialog";
import { useFormat } from "@shared/format";
import { useSettingsTrail } from "@shared/more-pages";
import { PageAction, PagePrimary } from "@shared/ui/PageActions";
import { Folded } from "@shared/ui/Folded";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import surfaces from "@shared/ui/surfaces.module.css";
import { IconKey, IconPlus, IconRobot, IconSettings } from "@tabler/icons-react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import type { TFunction } from "i18next";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { refreshAttestation, sendKeyChange, useKeys } from "./api";
import { useProblemOf } from "./DisputeForm";
import { useKeyName } from "./key-names";
import { type KeyEditing, KeyForm } from "./KeyForms";
import { isLive } from "./verification";

/** Every key change, from the person's own click only: no catalog action reaches it, so no agent can make one. */
const usePersonKeyChange = (projectId: string) => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (change: KeyChange) => sendKeyChange(projectId, change),
    onSuccess: () => refreshAttestation(queryClient, projectId),
  });
};

type AttestationT = TFunction<typeof NAMESPACES.attestation>;

/** Who signed the roster entry that added the key: a key trusted then, a recovery, or nobody. One the person trusts by hand needs nobody's. */
const authorizationOf = (t: AttestationT, { authorizedBy, trustedByMe, here }: RosterKey, nameOf: (keyId: string) => string): string | null => {
  if (authorizedBy === null) return here || trustedByMe ? null : t("keys.unauthorized");
  if (authorizedBy === "recovery") return t("keys.recovery");
  return t("keys.authorizedBy", { name: nameOf(authorizedBy) });
};

/** Whether a teammate's key came under the name of somebody who already had a trusted one, and nothing trusted vouches for it. */
const isNewUnderAName = (rosterKey: RosterKey, keys: readonly RosterKey[]): boolean =>
  !rosterKey.mine && !rosterKey.trusted && isLive(rosterKey) && keys.some((other) => other.keyId !== rosterKey.keyId && other.person === rosterKey.person && other.trusted);

/** How the key is trusted, and its colour: made on this device, compared by the person, first seen here, through another trusted key, or not at all. */
const trustOf = (t: AttestationT, rosterKey: RosterKey, keys: readonly RosterKey[], format: ReturnType<typeof useFormat>): { readonly words: string; readonly color: string } => {
  const trusted = (words: string) => ({ words, color: "teal" });
  if (rosterKey.trustedByMe && rosterKey.here) return trusted(t("keys.here"));
  if (rosterKey.trustedByMe) return trusted(t("keys.trusted"));
  if (rosterKey.trusted && rosterKey.firstSeen) return trusted(rosterKey.knownSince === null ? t("keys.known") : t("keys.knownSince", { at: format.dateTime(rosterKey.knownSince) }));
  if (rosterKey.trusted) return trusted(t("keys.trustedThrough"));
  return isNewUnderAName(rosterKey, keys) ? { words: t("keys.newKey"), color: "orange" } : { words: t("keys.untrusted"), color: "gray" };
};

const KeyCard = ({ rosterKey, keys, onEdit }: Readonly<{ rosterKey: RosterKey; keys: readonly RosterKey[]; onEdit: (editing: KeyEditing) => void }>) => {
  const { t } = useTranslation(NAMESPACES.attestation);
  const format = useFormat();
  const actionName = useActionName();
  const keyName = useKeyName();
  const live = isLive(rosterKey);
  const { grant } = rosterKey;
  const name = keyName(rosterKey);
  /** Another key of the roster by its name; one the roster does not hold by its id. */
  const nameOf = (keyId: string): string => {
    const other = keys.find((key) => key.keyId === keyId);
    return other === undefined ? keyId : keyName(other);
  };
  const authorization = authorizationOf(t, rosterKey, nameOf);
  const trust = trustOf(t, rosterKey, keys, format);
  return (
    <Paper
      p="sm"
      radius="md"
      className={surfaces.solid}
      data-testid="roster-key"
      data-key={rosterKey.keyId}
      data-live={String(live)}
      data-trusted={String(rosterKey.trusted)}
      style={{ opacity: live ? 1 : 0.7 }}
    >
      <Stack gap={6}>
        <Group gap="xs" wrap="wrap">
          {rosterKey.kind === "agent" ? <IconRobot size={16} /> : <IconKey size={16} />}
          <Text size="sm" fw={600}>
            {rosterKey.person}
          </Text>
          {name !== t(`keys.kinds.${rosterKey.kind}`) && <Text size="sm">{name}</Text>}
          <Badge variant="light">{t(`keys.kinds.${rosterKey.kind}`)}</Badge>
          <Badge variant="light" color={trust.color}>
            {trust.words}
          </Badge>
          {!live && (
            <Badge variant="light" color="grape">
              {t("keys.revokedAt", { at: format.dateTime(rosterKey.revokedAt) })}
            </Badge>
          )}
        </Group>
        <Stack gap={2}>
          <Text size="xs" fw={600}>
            {t("keys.fingerprint")}
          </Text>
          <Code dir="ltr" style={{ alignSelf: "flex-start", overflowWrap: "anywhere" }}>{rosterKey.fingerprint}</Code>
          <Text size="xs" c="dimmed">
            <bdi>{t("action.key", { keyId: rosterKey.keyId })}</bdi>
          </Text>
        </Stack>
        <Text size="xs">{t("keys.addedAt", { at: format.dateTime(rosterKey.addedAt) })}</Text>
        {rosterKey.broughtBy !== null && <Text size="xs">{t("keys.broughtBy", { name: rosterKey.broughtBy })}</Text>}
        {isNewUnderAName(rosterKey, keys) && <Text size="xs" role="note">{t("keys.newKeyNote", { name: rosterKey.person })}</Text>}
        {authorization !== null && !rosterKey.firstSeen && !isNewUnderAName(rosterKey, keys) && (
          <Text size="xs" data-testid="authorized-by">
            {authorization}
          </Text>
        )}
        {rosterKey.replacedBy !== null && <Text size="xs">{t("keys.replacedBy", { name: nameOf(rosterKey.replacedBy) })}</Text>}
        {grant !== null && (
          <Text size="xs">
            {t("keys.grant", { list: format.names(grant.actions.map(actionName)) })} {grant.until === null ? t("keys.grantUntilRevoked") : t("keys.grantUntil", { at: format.dateTime(grant.until) })}
          </Text>
        )}
        {live && (
          <Group gap="xs">
            {!rosterKey.trustedByMe && (
              <Button size="compact-xs" variant="light" aria-label={t("keys.trustOf", { name })} onClick={() => { onEdit({ op: "trust", key: rosterKey }); }}>
                {t("keys.trust")}
              </Button>
            )}
            {rosterKey.mine && rosterKey.kind === "device" && rosterKey.here && (
              <Button size="compact-xs" variant="light" aria-label={t("keys.rotateOf", { name })} onClick={() => { onEdit({ op: "rotate", key: rosterKey }); }}>
                {t("keys.rotate")}
              </Button>
            )}
            {rosterKey.mine && (
              <Button size="compact-xs" variant="subtle" color="red" aria-label={t("keys.revokeOf", { name })} onClick={() => { onEdit({ op: "revoke", key: rosterKey }); }}>
                {t("keys.revoke")}
              </Button>
            )}
          </Group>
        )}
        {live && rosterKey.mine && rosterKey.kind === "device" && !rosterKey.here && (
          <Text size="xs" c="dimmed">
            {t("keys.rotateThere")}
          </Text>
        )}
      </Stack>
    </Paper>
  );
};

/** How many of the agents' keys show before the rest wait behind a click. */
const AGENT_KEYS_SHOWN = 1;

/**
 * People's keys first, the ones nobody checked at the top, then the agents', newest first and folded:
 * an agent gets a key for each conversation it signs in.
 */
const Roster = ({ keys, onEdit }: Readonly<{ keys: readonly RosterKey[]; onEdit: (editing: KeyEditing) => void }>) => {
  const { t } = useTranslation(NAMESPACES.attestation);
  const card = (rosterKey: RosterKey) => <KeyCard key={rosterKey.keyId} rosterKey={rosterKey} keys={keys} onEdit={onEdit} />;
  const unchecked = (rosterKey: RosterKey) => Number(isNewUnderAName(rosterKey, keys));
  const people = keys.filter((key) => key.kind === "device").sort((a, b) => unchecked(b) - unchecked(a));
  const agents = keys.filter((key) => key.kind === "agent").sort((a, b) => b.addedAt.localeCompare(a.addedAt));
  if (keys.length === 0) return <Text size="sm" c="dimmed">{t("keys.empty")}</Text>;
  return (
    <>
      {people.length > 0 && <Text size="sm" fw={600}>{t("keys.ofPeople")}</Text>}
      {people.map(card)}
      {agents.length > 0 && (
        <Stack gap={2}>
          <Text size="sm" fw={600}>{t("keys.ofAgents")}</Text>
          <Text size="xs" c="dimmed">{t("keys.ofAgentsNote")}</Text>
        </Stack>
      )}
      <Folded items={agents} rows={AGENT_KEYS_SHOWN}>{card}</Folded>
    </>
  );
};

const TITLE_KEYS = { register: "keys.register", grant: "keys.grantNew", rotate: "keys.rotate", revoke: "keys.revoke", trust: "keys.trust" } as const;

/**
 * The roster's keys with their whole history, and the person's own trust in each. Registering,
 * rotating, revoking, trusting and granting each open a form, and only its button sends the change.
 * `first` is a project where nothing is signed: it says what signing is for, and offers the first key alone.
 */
export const KeysSection = ({ projectId, first = false }: Readonly<{ projectId: string; first?: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.attestation);
  const keys = useKeys(projectId);
  const change = usePersonKeyChange(projectId);
  const problemOf = useProblemOf();
  const [editing, setEditing] = useState<KeyEditing | null>(null);
  const open = (next: KeyEditing) => {
    change.reset();
    setEditing(next);
  };
  const close = () => {
    change.reset();
    setEditing(null);
  };
  const [signing] = useSettingsTrail("attestation");
  const list = keys.data?.keys;
  // Only a trusted key of this device can vouch for an agent's.
  const mayGrant = list?.some((key) => key.kind === "device" && key.here && key.trusted && isLive(key)) === true;
  return (
    <Section title={t("keys.label")}>
      <Stack gap="sm">
        {first ? (
          <>
            <Text size="sm">{t("start")}</Text>
            <Text size="sm">{t("startKey")}</Text>
          </>
        ) : (
          <Text size="sm">{t("keys.intro")}</Text>
        )}
        {first ? (
          <Group>
            {signing !== undefined && (
              <Button component={Link} to={signing.to} size="xs" leftSection={<IconSettings size={14} />}>
                {t("openSigning")}
              </Button>
            )}
            <Button size="xs" variant="light" leftSection={<IconPlus size={14} />} disabled={keys.data === undefined} onClick={() => { open({ op: "register" }); }}>
              {t("keys.register")}
            </Button>
          </Group>
        ) : (
          <>
            {list !== undefined && <PagePrimary label={t("keys.register")} onClick={() => { open({ op: "register" }); }} />}
            <PageAction label={t("keys.grantNew")} icon={<IconRobot size={16} />} disabled={!mayGrant} onClick={() => { open({ op: "grant" }); }} />
          </>
        )}
        {!first && list !== undefined && !mayGrant && (
          <Text size="xs" c="dimmed">
            {t("keys.grantNeedsKey")}
          </Text>
        )}
        <QueryState isPending={keys.isPending} error={keys.error} hasData={list !== undefined} onRetry={() => void keys.refetch()}>
          {list !== undefined && !first && <Roster keys={list} onEdit={open} />}
        </QueryState>
      </Stack>
      <Dialog opened={editing !== null} onClose={close} title={editing === null ? "" : t(TITLE_KEYS[editing.op])}>
        {editing !== null && keys.data !== undefined && (
          <KeyForm editing={editing} projectId={projectId} person={keys.data.person} busy={change.isPending} problem={problemOf(change.error)} onSend={(next) => { change.mutate(next, { onSuccess: close }); }} onCancel={close} />
        )}
      </Dialog>
    </Section>
  );
};
