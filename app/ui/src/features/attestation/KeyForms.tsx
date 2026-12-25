import type { KeyChange, RosterKey } from "@contracts/attestation";
import { NAMESPACES } from "@core/constants";
import { Alert, Button, Code, Group, MultiSelect, Select, Stack, Text, TextInput } from "@mantine/core";
import { useActionName, useSignableActions } from "@shared/attestation/action-names";
import { useSessions } from "@shared/chat/api";
import { StateView } from "@shared/ui/StateView";
import { useReading } from "@shared/ui/use-reading";
import { type ReactNode, type SyntheticEvent, useState } from "react";
import { useTranslation } from "react-i18next";
import { useHalfTyped } from "@shared/hooks/use-half-typed";
import { isAhead, isoTimeOf, isPast } from "@shared/local-time";
import { useKeyName } from "./key-names";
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

/** One key change's form: its fields, why the last try failed, Cancel, and the one button that sends. */
const Form = ({ op, label, busy, problem, isDisabled = false, danger = false, onSubmit, onCancel, children }: Readonly<{
  op: KeyEditing["op"];
  label: string;
  busy: boolean;
  problem: string | null;
  isDisabled?: boolean;
  danger?: boolean;
  onSubmit: () => void;
  onCancel: () => void;
  children: ReactNode;
}>) => {
  const { t: tCommon } = useTranslation();
  const submit = (event: SyntheticEvent) => {
    event.preventDefault();
    if (!busy) onSubmit();
  };
  return (
    <form onSubmit={submit} noValidate data-testid="key-form" data-op={op}>
      <Stack gap="sm">
        {children}
        {problem !== null && <StateView state={{ kind: "failed", message: problem }} />}
        <Group justify="flex-end">
          <Button variant="default" onClick={onCancel} disabled={busy}>
            {tCommon("actions.cancel")}
          </Button>
          <Button type="submit" {...(danger ? { color: "red" } : {})} disabled={isDisabled} loading={busy}>
            {label}
          </Button>
        </Group>
      </Stack>
    </form>
  );
};

/** A new key for this device, for the name the person goes by. It asks for one only while they have none, which then is their name everywhere. */
const RegisterForm = ({ person, onSend, ...form }: Readonly<FormProps & { person: string | null }>) => {
  const { t } = useTranslation(NAMESPACES.attestation);
  const [label, setLabel] = useState("");
  const [name, setName] = useState("");
  const [tried, setTried] = useState(false);
  const isUnnamed = person === null && name.trim() === "";
  const isUnlabelled = label.trim() === "";
  const send = () => {
    setTried(true);
    if (!isUnnamed && !isUnlabelled) onSend({ op: "register", label: label.trim(), ...(person === null ? { person: name.trim() } : {}) });
  };
  return (
    <Form op="register" label={t("forms.registerSend")} onSubmit={send} {...form}>
      {person === null ? (
        <TextInput data-autofocus label={t("forms.person")} description={t("forms.personHint")} value={name} onChange={(event) => { setName(event.currentTarget.value); }} error={tried && isUnnamed && t("forms.personNeeded")} required />
      ) : (
        <Text size="sm">{t("forms.registerAs", { name: person })}</Text>
      )}
      <TextInput {...(person === null ? {} : { "data-autofocus": true })} label={t("forms.label")} description={t("forms.labelHint")} value={label} onChange={(event) => { setLabel(event.currentTarget.value); }} error={tried && isUnlabelled && t("forms.labelNeeded")} required />
    </Form>
  );
};

const RotateForm = ({ rosterKey, onSend, ...form }: Readonly<FormProps & { rosterKey: RosterKey }>) => {
  const { t } = useTranslation(NAMESPACES.attestation);
  const nameOf = useKeyName();
  return (
    <Form op="rotate" label={t("forms.rotateSend")} onSubmit={() => { onSend({ op: "rotate", keyId: rosterKey.keyId }); }} {...form}>
      <Text size="sm">{t("forms.rotateBody", { name: nameOf(rosterKey) })}</Text>
    </Form>
  );
};

const RevokeForm = ({ rosterKey, onSend, ...form }: Readonly<FormProps & { rosterKey: RosterKey }>) => {
  const { t } = useTranslation(NAMESPACES.attestation);
  const nameOf = useKeyName();
  const [since, setSince] = useState("");
  const sinceTime = useHalfTyped();
  const [now, setNow] = useState(() => new Date());
  const send = () => {
    const at = new Date();
    setNow(at);
    if (sinceTime.check() || isAhead(since, at)) return;
    const uncertainSince = isoTimeOf(since);
    onSend(uncertainSince === null ? { op: "revoke", keyId: rosterKey.keyId } : { op: "revoke", keyId: rosterKey.keyId, uncertainSince });
  };
  return (
    <Form op="revoke" danger label={t("forms.revokeSend")} onSubmit={send} {...form}>
      <Text size="sm">{t("forms.revokeBody", { name: nameOf(rosterKey) })}</Text>
      <TextInput
        {...sinceTime.field}
        type="datetime-local"
        label={t("forms.uncertainSince")}
        description={t("forms.uncertainHint")}
        inputWrapperOrder={["label", "input", "description", "error"]}
        value={since}
        onChange={(event) => { setSince(event.currentTarget.value); }}
        error={sinceTime.problem ?? (isAhead(since, now) && t("forms.uncertainAhead"))}
      />
    </Form>
  );
};

/** The person types the fingerprint they read on the device itself; the roster's copy alone never earns trust. */
const TrustForm = ({ rosterKey, onSend, ...form }: Readonly<FormProps & { rosterKey: RosterKey }>) => {
  const { t } = useTranslation(NAMESPACES.attestation);
  const [typed, setTyped] = useState("");
  const matches = sameFingerprint(rosterKey.fingerprint, typed);
  return (
    <Form op="trust" label={t("forms.trustSend")} isDisabled={!matches} onSubmit={() => { onSend({ op: "trust", keyId: rosterKey.keyId, fingerprint: typed.replace(/\s+/g, "") }); }} {...form}>
      <Text size="sm">{t("forms.trustBody")}</Text>
      <Stack gap={2}>
        <Text size="xs" fw={600}>
          {t("forms.roster")}
        </Text>
        <Code block dir="ltr">{rosterKey.fingerprint}</Code>
      </Stack>
      <TextInput data-autofocus label={t("forms.typed")} description={t("forms.typedHint")} value={typed} onChange={(event) => { setTyped(event.currentTarget.value); }} autoComplete="off" spellCheck={false} dir="ltr" required />
      {typed.trim() !== "" && (
        <Alert variant="light" color={matches ? "teal" : "red"} p="xs" data-testid="fingerprint-match" data-matches={String(matches)}>
          <Text size="xs">{matches ? t("forms.matches") : t("forms.differs")}</Text>
        </Alert>
      )}
    </Form>
  );
};

/** The choice that asks for a name of the project's own; no action goes by a blank name. */
const OTHER_ACTION = " ";

/** What a person puts between several names, in any of the app's languages. */
const COMMAS = /[,،，、]/;

/** A scoped key for one agent conversation: the actions it may sign, at least one, and until when. */
const GrantForm = ({ projectId, onSend, ...form }: Readonly<FormProps & { projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.attestation);
  const { t: tCommon } = useTranslation();
  const nameOf = useActionName();
  const signable = useSignableActions(projectId);
  const sessions = useSessions();
  const reading = useReading();
  // A conversation of another project never signs in this one.
  const here = (sessions.data?.sessions ?? []).filter((entry) => entry.projectId === null || entry.projectId === projectId);
  const [session, setSession] = useState<string | null>(null);
  const [picked, setPicked] = useState<string[]>([]);
  const [others, setOthers] = useState("");
  const [until, setUntil] = useState("");
  const untilTime = useHalfTyped();
  const [now, setNow] = useState(() => new Date());
  const [tried, setTried] = useState(false);
  const namesOther = picked.includes(OTHER_ACTION);
  const typed = others.split(COMMAS).map((name) => name.trim()).filter((name) => name !== "");
  const actions = [...new Set([...picked.filter((name) => name !== OTHER_ACTION), ...(namesOther ? typed : [])])];
  const send = () => {
    const at = new Date();
    setNow(at);
    setTried(true);
    if (untilTime.check() || session === null || picked.length === 0 || (namesOther && typed.length === 0) || isPast(until, at)) return;
    onSend({ op: "grant", agentSession: session, actions, until: isoTimeOf(until) });
  };
  return (
    <Form op="grant" label={t("forms.grantSend")} onSubmit={send} {...form}>
      <Select
        data-autofocus
        openOnFocus={false}
        label={t("forms.agentSession")}
        data={here.map((entry) => ({ value: entry.id, label: entry.title }))}
        value={session}
        onChange={setSession}
        nothingFoundMessage={sessions.data !== undefined && here.length === 0 ? t("forms.noSessions") : tCommon("states.noMatch")}
        searchable
        required
        {...reading(sessions)}
        {...(tried && session === null ? { error: t("forms.sessionNeeded") } : {})}
      />
      <MultiSelect
        label={t("forms.actions")}
        required
        data={[...signable.map((name) => ({ value: name, label: nameOf(name) })), { value: OTHER_ACTION, label: t("forms.actionOther") }]}
        value={picked}
        onChange={setPicked}
        nothingFoundMessage={t("forms.actionsNone")}
        searchable
        error={tried && picked.length === 0 && t("forms.actionsNeeded")}
      />
      {namesOther && (
        <TextInput
          label={t("forms.actionName")}
          description={t("forms.actionNameHint")}
          value={others}
          onChange={(event) => { setOthers(event.currentTarget.value); }}
          error={tried && typed.length === 0 && t("forms.actionNameNeeded")}
          dir="ltr"
          required
        />
      )}
      <TextInput
        {...untilTime.field}
        type="datetime-local"
        label={t("forms.until")}
        description={t("forms.untilHint")}
        inputWrapperOrder={["label", "input", "description", "error"]}
        value={until}
        onChange={(event) => { setUntil(event.currentTarget.value); }}
        error={untilTime.problem ?? (isPast(until, now) && t("forms.untilPast"))}
      />
    </Form>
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
