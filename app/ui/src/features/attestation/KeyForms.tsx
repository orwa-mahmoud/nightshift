import type { KeyChange, RosterKey } from "@contracts/attestation";
import { NAMESPACES } from "@core/constants";
import { Alert, Button, Code, Group, MultiSelect, Select, Stack, Text, TextInput } from "@mantine/core";
import { useActionName, useSignableActions } from "@shared/attestation/action-names";
import { useSessions } from "@shared/chat/api";
import { StateView } from "@shared/ui/StateView";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { isoTimeOf } from "@shared/local-time";
import { sameFingerprint } from "./verification";

/** Which key change the person opened: a new device key, an agent's grant, or one of the roster's keys. */
export type KeyEditing =
  | { readonly op: "register" }
  | { readonly op: "grant" }
  | { readonly op: "rotate" | "revoke" | "trust"; readonly key: RosterKey };

interface FormProps {
  readonly busy: boolean;
  readonly problem: string | null;
  readonly onSend: (change: KeyChange) => void;
  readonly onCancel: () => void;
}

/** Cancel and the one button that sends, the only way a change leaves the form. */
const Buttons = ({ busy, disabled, label, danger = false, onSend, onCancel }: Readonly<{ busy: boolean; disabled: boolean; label: string; danger?: boolean; onSend: () => void; onCancel: () => void }>) => {
  const { t: tCommon } = useTranslation();
  return (
    <Group justify="flex-end">
      <Button variant="default" onClick={onCancel}>
        {tCommon("actions.cancel")}
      </Button>
      <Button {...(danger ? { color: "red" } : {})} disabled={disabled} loading={busy} onClick={onSend}>
        {label}
      </Button>
    </Group>
  );
};

const Problem = ({ problem }: Readonly<{ problem: string | null }>) => (problem === null ? null : <StateView state={{ kind: "failed", message: problem }} />);

/** A new key for this device, for the name the person goes by. It asks for one only while they have none, which then is their name everywhere. */
const RegisterForm = ({ person, busy, problem, onSend, onCancel }: Readonly<FormProps & { person: string | null }>) => {
  const { t } = useTranslation(NAMESPACES.attestation);
  const [label, setLabel] = useState("");
  const [name, setName] = useState("");
  const given = name.trim();
  return (
    <Stack gap="sm" data-testid="key-form" data-op="register">
      {person === null ? (
        <TextInput label={t("forms.person")} description={t("forms.personHint")} value={name} onChange={(event) => { setName(event.currentTarget.value); }} required />
      ) : (
        <Text size="sm">{t("forms.registerAs", { name: person })}</Text>
      )}
      <TextInput label={t("forms.label")} description={t("forms.labelHint")} value={label} onChange={(event) => { setLabel(event.currentTarget.value); }} required />
      <Problem problem={problem} />
      <Buttons busy={busy} disabled={label.trim() === "" || (person === null && given === "")} label={t("forms.registerSend")} onSend={() => { onSend({ op: "register", label: label.trim(), ...(person === null ? { person: given } : {}) }); }} onCancel={onCancel} />
    </Stack>
  );
};

const RotateForm = ({ rosterKey, busy, problem, onSend, onCancel }: Readonly<FormProps & { rosterKey: RosterKey }>) => {
  const { t } = useTranslation(NAMESPACES.attestation);
  return (
    <Stack gap="sm" data-testid="key-form" data-op="rotate">
      <Text size="sm">{t("forms.rotateBody", { keyId: rosterKey.keyId })}</Text>
      <Problem problem={problem} />
      <Buttons busy={busy} disabled={false} label={t("forms.rotateSend")} onSend={() => { onSend({ op: "rotate", keyId: rosterKey.keyId }); }} onCancel={onCancel} />
    </Stack>
  );
};

const RevokeForm = ({ rosterKey, busy, problem, onSend, onCancel }: Readonly<FormProps & { rosterKey: RosterKey }>) => {
  const { t } = useTranslation(NAMESPACES.attestation);
  const [since, setSince] = useState("");
  const send = () => {
    const uncertainSince = isoTimeOf(since);
    onSend(uncertainSince === null ? { op: "revoke", keyId: rosterKey.keyId } : { op: "revoke", keyId: rosterKey.keyId, uncertainSince });
  };
  return (
    <Stack gap="sm" data-testid="key-form" data-op="revoke">
      <Text size="sm">{t("forms.revokeBody", { keyId: rosterKey.keyId })}</Text>
      <TextInput type="datetime-local" label={t("forms.uncertainSince")} description={t("forms.uncertainHint")} value={since} onChange={(event) => { setSince(event.currentTarget.value); }} />
      <Problem problem={problem} />
      <Buttons busy={busy} disabled={false} danger label={t("forms.revokeSend")} onSend={send} onCancel={onCancel} />
    </Stack>
  );
};

/** The person types the fingerprint they read on the device itself; the roster's copy alone never earns trust. */
const TrustForm = ({ rosterKey, busy, problem, onSend, onCancel }: Readonly<FormProps & { rosterKey: RosterKey }>) => {
  const { t } = useTranslation(NAMESPACES.attestation);
  const [typed, setTyped] = useState("");
  const matches = sameFingerprint(rosterKey.fingerprint, typed);
  return (
    <Stack gap="sm" data-testid="key-form" data-op="trust">
      <Text size="sm">{t("forms.trustBody")}</Text>
      <Stack gap={2}>
        <Text size="xs" fw={600}>
          {t("forms.roster")}
        </Text>
        <Code block>{rosterKey.fingerprint}</Code>
      </Stack>
      <TextInput label={t("forms.typed")} value={typed} onChange={(event) => { setTyped(event.currentTarget.value); }} autoComplete="off" spellCheck={false} />
      {typed.trim() !== "" && (
        <Alert variant="light" color={matches ? "teal" : "red"} p="xs" data-testid="fingerprint-match" data-matches={String(matches)}>
          <Text size="xs">{matches ? t("forms.matches") : t("forms.differs")}</Text>
        </Alert>
      )}
      <Problem problem={problem} />
      <Buttons busy={busy} disabled={!matches} label={t("forms.trustSend")} onSend={() => { onSend({ op: "trust", keyId: rosterKey.keyId, fingerprint: typed.replace(/\s+/g, "") }); }} onCancel={onCancel} />
    </Stack>
  );
};

/** A scoped key for one agent session: the actions it may sign, at least one, and until when. */
const GrantForm = ({ projectId, busy, problem, onSend, onCancel }: Readonly<FormProps & { projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.attestation);
  const nameOf = useActionName();
  const signable = useSignableActions(projectId);
  const sessions = useSessions().data?.sessions ?? [];
  const [session, setSession] = useState<string | null>(null);
  const [actions, setActions] = useState<string[]>([]);
  const [until, setUntil] = useState("");
  const [search, setSearch] = useState("");
  const typed = search.trim();
  const names = [...new Set([...signable, ...actions])];
  const options = names.map((name) => ({ value: name, label: nameOf(name) }));
  return (
    <Stack gap="sm" data-testid="key-form" data-op="grant">
      <Select
        label={t("forms.agentSession")}
        data={sessions.map((entry) => ({ value: entry.id, label: entry.title }))}
        value={session}
        onChange={setSession}
        searchable
        required
      />
      <MultiSelect
        label={t("forms.actions")}
        required
        description={t("forms.actionsHint")}
        data={typed === "" || names.includes(typed) ? options : [...options, { value: typed, label: t("forms.actionTyped", { name: typed }) }]}
        value={actions}
        onChange={setActions}
        searchable
        searchValue={search}
        onSearchChange={setSearch}
      />
      <TextInput type="datetime-local" label={t("forms.until")} description={t("forms.untilHint")} value={until} onChange={(event) => { setUntil(event.currentTarget.value); }} />
      <Problem problem={problem} />
      <Buttons
        busy={busy}
        disabled={session === null || actions.length === 0}
        label={t("forms.grantSend")}
        onSend={() => { if (session !== null) onSend({ op: "grant", agentSession: session, actions: [...actions], until: isoTimeOf(until) }); }}
        onCancel={onCancel}
      />
    </Stack>
  );
};

/** The form for the change the person opened; each sends only on its own button. */
export const KeyForm = ({ editing, projectId, person, ...props }: Readonly<FormProps & { editing: KeyEditing; projectId: string; person: string | null }>) => {
  switch (editing.op) {
    case "register":
      return <RegisterForm person={person} {...props} />;
    case "grant":
      return <GrantForm projectId={projectId} {...props} />;
    case "rotate":
      return <RotateForm rosterKey={editing.key} {...props} />;
    case "revoke":
      return <RevokeForm rosterKey={editing.key} {...props} />;
    case "trust":
      return <TrustForm rosterKey={editing.key} {...props} />;
  }
};
