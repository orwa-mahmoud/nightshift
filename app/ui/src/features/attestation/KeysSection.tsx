import type { KeyChange, RosterKey } from "@contracts/attestation";
import { NAMESPACES } from "@core/constants";
import { Badge, Button, Code, Group, Paper, Stack, Text } from "@mantine/core";
import { useActionName } from "@shared/attestation/action-names";
import { Dialog } from "@shared/ui/Dialog";
import { useFormat } from "@shared/format";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import surfaces from "@shared/ui/surfaces.module.css";
import { IconKey, IconPlus, IconRobot } from "@tabler/icons-react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import type { TFunction } from "i18next";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { refreshAttestation, sendKeyChange, useKeys } from "./api";
import { useProblemOf } from "./DisputeForm";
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

/** Who signed the roster entry that added the key: a key trusted then, a recovery, or nobody. A first key made on this device needs nobody's. */
const authorizationOf = (t: AttestationT, { authorizedBy, here }: RosterKey): string | null => {
  if (authorizedBy === null) return here ? null : t("keys.unauthorized");
  if (authorizedBy === "recovery") return t("keys.recovery");
  return t("keys.authorizedBy", { keyId: authorizedBy });
};

/** How the key is trusted: made on this device, by the person directly, through another trusted key, or not at all. */
const trustOf = (t: AttestationT, rosterKey: RosterKey): string => {
  if (rosterKey.trustedByMe && rosterKey.here) return t("keys.here");
  if (rosterKey.trustedByMe) return t("keys.trusted");
  if (rosterKey.trusted) return t("keys.trustedThrough");
  return t("keys.untrusted");
};

const KeyCard = ({ rosterKey, onEdit }: Readonly<{ rosterKey: RosterKey; onEdit: (editing: KeyEditing) => void }>) => {
  const { t } = useTranslation(NAMESPACES.attestation);
  const format = useFormat();
  const nameOf = useActionName();
  const live = isLive(rosterKey);
  const { grant } = rosterKey;
  const authorization = authorizationOf(t, rosterKey);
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
          {rosterKey.kind === "device" && <Text size="sm">{rosterKey.label}</Text>}
          <Badge variant="light">{t(`keys.kinds.${rosterKey.kind}`)}</Badge>
          <Badge variant="light" color={rosterKey.trusted ? "teal" : "gray"}>
            {trustOf(t, rosterKey)}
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
          <Code>{rosterKey.fingerprint}</Code>
        </Stack>
        <Text size="xs">{t("keys.addedAt", { at: format.dateTime(rosterKey.addedAt) })}</Text>
        {authorization !== null && (
          <Text size="xs" data-testid="authorized-by">
            {authorization}
          </Text>
        )}
        {rosterKey.replacedBy !== null && <Text size="xs">{t("keys.replacedBy", { keyId: rosterKey.replacedBy })}</Text>}
        {grant !== null && (
          <Text size="xs">
            {t("keys.grant", { list: grant.actions.map(nameOf).join(", ") })} {grant.until === null ? t("keys.grantUntilRevoked") : t("keys.grantUntil", { at: format.dateTime(grant.until) })}
          </Text>
        )}
        {live && (
          <Group gap="xs">
            {!rosterKey.trustedByMe && (
              <Button size="compact-xs" variant="light" aria-label={t("keys.trustOf", { keyId: rosterKey.keyId })} onClick={() => { onEdit({ op: "trust", key: rosterKey }); }}>
                {t("keys.trust")}
              </Button>
            )}
            {rosterKey.mine && rosterKey.kind === "device" && (
              <Button size="compact-xs" variant="light" aria-label={t("keys.rotateOf", { keyId: rosterKey.keyId })} onClick={() => { onEdit({ op: "rotate", key: rosterKey }); }}>
                {t("keys.rotate")}
              </Button>
            )}
            {rosterKey.mine && (
              <Button size="compact-xs" variant="subtle" color="red" aria-label={t("keys.revokeOf", { keyId: rosterKey.keyId })} onClick={() => { onEdit({ op: "revoke", key: rosterKey }); }}>
                {t("keys.revoke")}
              </Button>
            )}
          </Group>
        )}
      </Stack>
    </Paper>
  );
};

const TITLE_KEYS = { register: "keys.register", grant: "keys.grantNew", rotate: "keys.rotate", revoke: "keys.revoke", trust: "keys.trust" } as const;

/** The command that signs a record in a terminal. */
const SIGN_COMMAND = "ns sign";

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
  const list = keys.data?.keys;
  return (
    <Section title={t("keys.label")}>
      <Stack gap="sm">
        {first ? (
          <>
            <Text size="sm">{t("start")}</Text>
            <Text size="sm">{t("startKey", { command: SIGN_COMMAND })}</Text>
          </>
        ) : (
          <Text size="sm">{t("keys.intro")}</Text>
        )}
        <Group gap="xs">
          <Button size="xs" leftSection={<IconPlus size={14} />} disabled={keys.data === undefined} onClick={() => { open({ op: "register" }); }}>
            {t("keys.register")}
          </Button>
          {!first && (
            <Button size="xs" variant="light" leftSection={<IconRobot size={14} />} onClick={() => { open({ op: "grant" }); }}>
              {t("keys.grantNew")}
            </Button>
          )}
        </Group>
        <QueryState isPending={keys.isPending} error={keys.error} hasData={list !== undefined} onRetry={() => void keys.refetch()}>
          {list !== undefined && !first && (list.length === 0 ? <Text size="sm" c="dimmed">{t("keys.empty")}</Text> : list.map((rosterKey) => <KeyCard key={rosterKey.keyId} rosterKey={rosterKey} onEdit={open} />))}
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
