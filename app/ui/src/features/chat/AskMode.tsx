import { APPROVAL_POLICIES, type ApprovalPolicy } from "@contracts/catalog";
import { type Delegation, DELEGATION_LEVELS } from "@contracts/delegation";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Radio, Stack, Text } from "@mantine/core";
import { useFailureText } from "@shared/api/failure";
import { reportError } from "@shared/api/report-error";
import { refreshDelegations, revokeDelegation, useDelegations } from "@shared/delegation/api";
import { kindOf, useChangeWords } from "@shared/delegation/change-words";
import { projectById, useProjects } from "@shared/projects/use-projects";
import { IconBolt, IconHandStop, IconShieldHalf } from "@tabler/icons-react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useId, useRef } from "react";
import { useTranslation } from "react-i18next";
import { ChoiceMenu } from "./ChoiceMenu";
import classes from "./chat.module.css";

const WIDTH = 320;
const CHOICES = Object.values(APPROVAL_POLICIES);
/** A raised hand stops and asks, half a shield asks about what matters, and a bolt goes ahead. */
const SIGNS = { [APPROVAL_POLICIES.writes]: IconHandStop, [APPROVAL_POLICIES.destructive]: IconShieldHalf, [APPROVAL_POLICIES.never]: IconBolt } as const;
const Sign = ({ mode }: Readonly<{ mode: ApprovalPolicy }>) => {
  const Icon = SIGNS[mode];
  return <Icon size={18} style={{ flex: "none" }} aria-hidden />;
};

/** One kind of change the person allowed here, and the way to take it back. */
const Allowed = ({ delegation, onTaken }: Readonly<{ delegation: Delegation; onTaken: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.approval);
  const client = useQueryClient();
  const projects = useProjects();
  const says = useChangeWords();
  const failureText = useFailureText();
  const taking = useMutation({ mutationFn: () => revokeDelegation(delegation.id), onSuccess: () => { refreshDelegations(client); onTaken(); }, onError: (error) => { reportError(error, "delegation.revoke"); } });
  const [action = ""] = delegation.actions;
  const kind = kindOf(action);
  const what = [kind === null ? says(action, action) : t(`kinds.${kind}`), projectById(projects.data, delegation.projects[0] ?? "")?.name].filter((part) => part !== undefined).join(" · ");
  return (
    <li data-testid="allowed-here">
      <Group gap="xs" wrap="nowrap" justify="space-between">
        <Text size="xs" style={{ minWidth: 0, overflowWrap: "anywhere" }}>{what}</Text>
        <Button size="compact-xs" variant="subtle" style={{ flex: "none" }} aria-label={t("takeBackWhat", { what })} loading={taking.isPending} onClick={() => { taking.mutate(); }}>
          {t("takeBack")}
        </Button>
      </Group>
      {taking.error !== null && <Text size="xs" c="red" role="alert">{failureText(taking.error)}</Text>}
    </li>
  );
};

const AllowedList = ({ title, delegations, onTaken }: Readonly<{ title: string; delegations: readonly Delegation[]; onTaken: () => void }>) => {
  const label = useId();
  if (delegations.length === 0) return null;
  return (
    <section aria-labelledby={label} className={classes.allowed}>
      <Text id={label} size="xs" fw={600}>{title}</Text>
      <ul>{delegations.map((delegation) => <Allowed key={delegation.id} delegation={delegation} onTaken={onTaken} />)}</ul>
    </section>
  );
};

/** What the person lets this conversation's agent change without asking: until it ends, or in every conversation, and until they take it back. */
const AllowedHere = ({ sessionId, onTaken }: Readonly<{ sessionId: string | null; onTaken: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.approval);
  const standing = (useDelegations().data?.delegations ?? []).filter((delegation) => delegation.revokedAt === null && delegation.level === DELEGATION_LEVELS.execute);
  return (
    <>
      {sessionId !== null && <AllowedList title={t("allowedHere")} delegations={standing.filter((delegation) => delegation.conversation === sessionId)} onTaken={onTaken} />}
      <AllowedList title={t("allowedAlways")} delegations={standing.filter((delegation) => delegation.conversation === null && delegation.representative === null)} onTaken={onTaken} />
    </>
  );
};

/**
 * Whether this conversation's agent asks before it changes Nightshift's records. Its sign tells the
 * choice and opens the others, with what was allowed here so far. What the agent may do with files
 * and commands is the agent's own permission, and is not chosen here.
 */
export const AskMode = ({ sessionId, mode, agent, onChange }: Readonly<{ sessionId: string | null; mode: ApprovalPolicy; agent: string; onChange: (mode: ApprovalPolicy) => void }>) => {
  const { t } = useTranslation(NAMESPACES.approval);
  const { t: tSettings } = useTranslation(NAMESPACES.settings);
  /** Takes the focus from a row that is taken back, so the keyboard stays in the menu. */
  const menu = useRef<HTMLDivElement>(null);
  return (
    <ChoiceMenu sign={<Sign mode={mode} />} says={t("mode.label", { mode: t(`mode.${mode}`) })} width={WIDTH} testId="chat-mode">
      <Stack gap="sm" ref={menu} tabIndex={-1} style={{ outline: "none" }}>
        <Radio.Group
          label={t("mode.title")}
          value={mode}
          onChange={(value) => {
            const chosen = CHOICES.find((choice) => choice === value);
            if (chosen !== undefined && chosen !== mode) onChange(chosen);
          }}
        >
          <Stack gap="xs" mt="xs">
            {CHOICES.map((choice) => <Radio key={choice} size="xs" value={choice} label={<Group gap={6} wrap="nowrap" align="flex-start"><Sign mode={choice} />{tSettings(`askBefore.${choice}`)}</Group>} />)}
          </Stack>
        </Radio.Group>
        <Text size="xs" c="dimmed">{t("mode.apart", { agent })}</Text>
        <AllowedHere sessionId={sessionId} onTaken={() => { menu.current?.focus(); }} />
      </Stack>
    </ChoiceMenu>
  );
};
