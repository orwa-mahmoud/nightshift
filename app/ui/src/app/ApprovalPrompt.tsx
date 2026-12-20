import type { Delegation } from "@contracts/delegation";
import type { Assignment, ShiftChecks, ShiftQuestions } from "@contracts/plans";
import { NO_CHARACTER, REVIEW_CHOICES } from "@contracts/plans";
import { COMPETITION_PACES } from "@contracts/shifts";
import { STRATEGIES } from "@contracts/timeline";
import { isLasting } from "@contracts/catalog";
import { DELEGATION_LEVELS } from "@contracts/delegation";
import { NAMESPACES } from "@core/constants";
import { Button, getDefaultZIndex, Group, ScrollArea, Stack, Text } from "@mantine/core";
import { Dialog } from "@shared/ui/Dialog";
import { useFailureText } from "@shared/api/failure";
import { reportError } from "@shared/api/report-error";
import { APPROVAL_MODES, type PendingApproval } from "@shared/catalog/catalog";
import { useCatalog, usePendingApprovals } from "@shared/catalog/context";
import { useSessions } from "@shared/chat/api";
import { ANSWERS } from "@shared/decisions/answer";
import { isRecord } from "@shared/catalog/arguments";
import { useShiftLines } from "@shared/records/shift-lines";
import { grantDelegation, refreshDelegations } from "@shared/delegation/api";
import { type Allowable, allowableOf, useChangeWords } from "@shared/delegation/change-words";
import { OnBehalfLines } from "@shared/delegation/OnBehalf";
import { seatOf } from "@contracts/agents";
import { useAgentTitle } from "@shared/agents/use-agents";
import { useAssignmentName } from "@shared/agents/use-assignment-name";
import { useSeatName } from "@shared/agents/use-seat-name";
import { useCharacterLookup } from "@shared/characters/characters";
import { projectById, useProjects } from "@shared/projects/use-projects";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { NAMES_A_RECORD, recordNames } from "./approval-names";
import { readTarget, ShiftTarget, STOPS } from "./ShiftTarget";
import classes from "./approval.module.css";

/** The arguments with a name of their own in the window; another shows under the name it has. */
const FACTS = ["answer", "note", "plan", "priority", "tags", "title", "what", "verify", "evidence", "commit", "commands", "checks", "questions", "hours", "coordinator", "builders", "seat", "heading", "place", "builder", "review", "fallback", "count", "pace", "groupSize", "candidates", "judge", "strategy", "names", "body", "text", "reason", "instructions", "prompt", "branch", "host", "model", "name", "path", "as", "trustFolder"] as const;
type FactName = (typeof FACTS)[number];
const isFact = (name: string): name is FactName => (FACTS as readonly string[]).includes(name);

/** An argument's value as a person reads it: words, a list between commas, or the parts of what nests. */
const readable = (value: unknown): string => {
  if (Array.isArray(value)) return value.map(readable).join(", ");
  if (typeof value === "object" && value !== null) return Object.values(value).map(readable).filter((part) => part !== "").join(" · ");
  return typeof value === "string" || typeof value === "number" || typeof value === "boolean" ? String(value) : "";
};

const isAnswer = (value: unknown): value is (typeof ANSWERS)[number] => (ANSWERS as readonly unknown[]).includes(value);

/** Says an argument's value: a choice the app has words for, in those words; any other as it is. */
const useArgumentWords = (projectId: string | null) => {
  const { t } = useTranslation(NAMESPACES.approval);
  const { t: tDecisions } = useTranslation(NAMESPACES.decisions);
  const { t: tPlans } = useTranslation(NAMESPACES.plans);
  const characterOf = useCharacterLookup();
  const assignmentName = useAssignmentName(projectId ?? undefined);
  const lines = useShiftLines();
  const nameOf = useSeatName(projectId ?? undefined);
  /** An agent and its model by the names the pickers give them. */
  const seatWords = (value: unknown): string => {
    const seat = typeof value === "string" ? seatOf(value) : null;
    return seat === null ? readable(value) : nameOf(seat);
  };
  /** Who a line of a plan names: the agent, the character by name and the skills it switches. */
  const agentWords = (value: unknown): string => {
    if (value === null) return "—";
    if (value === REVIEW_CHOICES.none) return tPlans("reviewNone");
    if (!isRecord(value)) return seatWords(value);
    const said = value as Assignment;
    const id: unknown = value.character;
    const character = typeof id === "string" && id !== NO_CHARACTER ? { id, name: characterOf(id)?.name ?? id } : said.character;
    const skills = (said.skills ?? []).map((skill) => `${skill.on ? "+" : "−"} ${skill.key}`);
    return [assignmentName(character === undefined ? said : { ...said, character }), ...skills].join(" · ");
  };
  const listWords = (value: unknown): string | null => (Array.isArray(value) ? value.map((each) => agentWords(each)).join("; ") : null);
  const builderWords = (value: Readonly<Record<string, unknown>>): string => {
    const seats = Array.isArray(value.seats) ? value.seats.filter(isRecord) : [];
    return lines.helpers(Number(value.atOnce), seats.map((each) => `${String(each.count)} × ${agentWords(each.seat)}.`));
  };
  const judgeWords = (value: Readonly<Record<string, unknown>>): string =>
    [...(value.coordinator === true ? [tPlans("agents.places.coordinator")] : []), ...(Array.isArray(value.agents) ? value.agents.map((each) => agentWords(each)) : []), ...(value.person === true ? [tPlans("competition.you")] : [])].join("; ");
  const words = new Map<string, (value: unknown) => string | null>([
    ["answer", (value) => (isAnswer(value) ? tDecisions(`answer.${value}`) : null)],
    ["checks", (value) => (isRecord(value) ? lines.checks({ count: null, ...value } as ShiftChecks) : null)],
    ["questions", (value) => (isRecord(value) ? lines.questions({ minutes: null, onTimeout: "default", ...value } as ShiftQuestions) : null)],
    ["builders", (value) => (isRecord(value) ? builderWords(value) : null)],
    ["coordinator", agentWords],
    ["builder", agentWords],
    ["review", agentWords],
    ["candidates", listWords],
    ["judge", (value) => (isRecord(value) ? judgeWords(value) : null)],
    ["strategy", (value) => { const strategy = Object.values(STRATEGIES).find((each) => each === value); return strategy === undefined ? null : tPlans(`competition.strategy.${strategy}.name`); }],
    ["pace", (value) => { const pace = Object.values(COMPETITION_PACES).find((each) => each === value); return pace === undefined ? null : tPlans(`competition.pace.${pace}`); }],
    ["seat", seatWords],
    ["fallback", (value) => (typeof value === "string" ? value.split(";").map((each) => seatWords(each.trim())).join(", ") : listWords(value))],
    ["trustFolder", (value) => (value === true ? t("trusts") : "")],
    ["hours", (value) => (typeof value === "number" ? lines.hours(value) : null)],
  ]);
  return (name: string, value: unknown): string => words.get(name)?.(value) ?? readable(value);
};

/** What a call would change, in the person's words: the record by its title, its project, and each thing said. */
const ChangeDetails = ({ waiting, projectId }: Readonly<{ waiting: PendingApproval; projectId: string | null }>) => {
  const { t } = useTranslation(NAMESPACES.approval);
  const says = useChangeWords();
  const client = useQueryClient();
  const projects = useProjects();
  const { call, descriptor } = waiting;
  const names = useQuery({ queryKey: ["approval-names", call.idempotencyKey], queryFn: () => recordNames(client, projectId ?? "", call.args), enabled: projectId !== null });
  // The shift the arguments name, or the open one the action acts on.
  const shiftId = [call.args.shiftId, descriptor.on?.shiftId].find((id) => typeof id === "string" && id !== "");
  const target = useQuery({ queryKey: ["approval-target", call.idempotencyKey], queryFn: () => readTarget(projectId ?? "", String(shiftId)), enabled: projectId !== null && shiftId !== undefined });
  const stops = STOPS.has(call.key);
  const project = projectId === null ? undefined : projectById(projects.data, projectId)?.name;
  // A revision only guards the change: it tells a person nothing.
  const named = new Set([...NAMES_A_RECORD, "projectId", "shiftId", "revision"]);
  const inWords = useArgumentWords(projectId);
  const facts = Object.entries(call.args).flatMap(([name, value]) => {
    const text = inWords(name, value);
    return named.has(name) || text === "" ? [] : [{ label: isFact(name) ? t(`facts.${name}`) : name, text }];
  });
  return (
    <Stack gap="xs">
      <Text fw={600}>{stops && target.data?.agent != null ? t("does.stopAgent") : says(call.key, descriptor.description)}</Text>
      {target.isError && <Text className={classes.record}><bdi>{String(shiftId)}</bdi></Text>}
      {target.data !== undefined && <ShiftTarget target={target.data} stops={stops} />}
      {(names.data ?? []).map((name) => (
        <Text key={name} className={classes.record} data-testid="approval-record">
          <bdi>{name}</bdi>
        </Text>
      ))}
      <ScrollArea.Autosize mah={220} type="auto">
        <dl className={classes.facts}>
          {project !== undefined && (
            <>
              <dt>{t("facts.project")}</dt>
              <dd><bdi>{project}</bdi></dd>
            </>
          )}
          {facts.map((fact) => (
            <div key={fact.label} className={classes.fact}>
              <dt>{fact.label}</dt>
              <dd><bdi>{fact.text}</bdi></dd>
            </div>
          ))}
        </dl>
      </ScrollArea.Autosize>
    </Stack>
  );
};

/** One held call: what it would change, who asks, and how far the person's yes goes. */
const Ask = ({ waiting }: Readonly<{ waiting: PendingApproval }>) => {
  const { t } = useTranslation(NAMESPACES.approval);
  const { t: tDelegation } = useTranslation(NAMESPACES.delegation);
  const catalog = useCatalog();
  const client = useQueryClient();
  const failureText = useFailureText();
  const says = useChangeWords();
  const agentTitle = useAgentTitle();
  const projects = useProjects();
  const sessions = useSessions();
  const draft = waiting.mode === APPROVAL_MODES.draft;
  const agent = waiting.origin?.onBehalf.agent ?? null;
  const allowable = waiting.origin === null || draft ? null : allowableOf(waiting.call, waiting.descriptor, waiting.origin.projectId);
  const named = waiting.call.args.projectId ?? waiting.descriptor.on?.projectId;
  const projectId = allowable?.projectId ?? (typeof named === "string" && named !== "" ? named : (waiting.origin?.projectId ?? null));
  const decide = (approved: boolean): void => {
    catalog.decide(waiting.call.idempotencyKey, approved).catch((error: unknown) => { reportError(error, `approval:${waiting.call.key}`); });
  };
  const allowing = useMutation({
    mutationFn: ({ to, conversation }: { to: Allowable; conversation: Delegation["conversation"] }) =>
      grantDelegation({ representative: waiting.origin?.onBehalf.representative ?? null, projects: [to.projectId], actions: to.actions, decisions: to.decisions, level: DELEGATION_LEVELS.execute, conversation }),
    onSuccess: () => {
      refreshDelegations(client);
      // This call first, then any other already waiting that the same yes covers.
      catalog.decide(waiting.call.idempotencyKey, true).then(() => catalog.reconsider()).catch((error: unknown) => { reportError(error, `approval:${waiting.call.key}`); });
    },
    onError: (error) => { reportError(error, "delegation.grant"); },
  });
  const title = sessions.data?.sessions.find((session) => session.id === agent?.sessionId)?.title;
  const asked = agent === null || title === undefined ? t("askedOutside") : t("asked", { agent: agentTitle(agent.host), conversation: title });
  return (
    <Stack gap="md" data-testid="approval" data-mode={waiting.mode}>
      <Text size="sm" c="dimmed">{draft ? tDelegation("draft.body") : asked}</Text>
      <ChangeDetails waiting={waiting} projectId={projectId} />
      {waiting.origin?.onBehalf.representative != null && <OnBehalfLines onBehalf={waiting.origin.onBehalf} />}
      {allowing.error !== null && <Text size="sm" c="red" role="alert">{failureText(allowing.error)}</Text>}
      <Group justify="flex-end" gap="xs">
        <Button variant="default" disabled={allowing.isPending} onClick={() => { decide(false); }}>
          {draft ? tDelegation("draft.discard") : t("decline")}
        </Button>
        {allowable !== null && agent !== null && (
          <Button variant="light" loading={allowing.isPending && allowing.variables.conversation !== null} disabled={allowing.isPending} onClick={() => { allowing.mutate({ to: allowable, conversation: agent.sessionId }); }}>
            {t("conversation")}
          </Button>
        )}
        <Button disabled={allowing.isPending} onClick={() => { decide(true); }}>{draft ? tDelegation("draft.send") : t("once")}</Button>
      </Group>
      {!draft && waiting.origin !== null && (allowable !== null || isLasting(waiting.descriptor)) && (
        <Group justify="space-between" gap="xs" wrap="nowrap" align="flex-start" className={classes.reach}>
          <Text size="xs" c="dimmed">
            {allowable === null ? t("asksEachTime") : t("covers", { kind: allowable.kind === null ? says(waiting.call.key, waiting.descriptor.description) : t(`kinds.${allowable.kind}`), project: projectById(projects.data, allowable.projectId)?.name ?? "" })}
          </Text>
          {allowable !== null && (
            <Button size="compact-xs" variant="subtle" style={{ flex: "none" }} disabled={allowing.isPending} onClick={() => { allowing.mutate({ to: allowable, conversation: null }); }}>
              {t("always")}
            </Button>
          )}
        </Group>
      )}
    </Stack>
  );
};

/**
 * Asks the person about each held call, one at a time, before it runs: an agent's call to allow
 * once, for the conversation or always, or to decline; or a draft the delegations allow it only to
 * prepare, which runs once the person sends it. Only these clicks widen what an agent may do.
 */
export const ApprovalPrompt = () => {
  const { t } = useTranslation(NAMESPACES.approval);
  const { t: tDelegation } = useTranslation(NAMESPACES.delegation);
  const catalog = useCatalog();
  const first = usePendingApprovals()[0];
  if (first === undefined) return null;
  const decline = (): void => {
    catalog.decide(first.call.idempotencyKey, false).catch((error: unknown) => { reportError(error, `approval:${first.call.key}`); });
  };
  return (
    // Above every dialog a screen may have open, so an agent's request can always be answered.
    <Dialog opened onClose={decline} size="lg" title={first.mode === APPROVAL_MODES.draft ? tDelegation("draft.title") : t("title")} centered zIndex={getDefaultZIndex("max")}>
      <Ask key={first.call.idempotencyKey} waiting={first} />
    </Dialog>
  );
};
