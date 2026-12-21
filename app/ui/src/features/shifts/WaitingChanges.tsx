import { ACTION_KINDS } from "@contracts/catalog";
import type { ExtendRequest, RuleChangeRequest, ShiftDetail, WaitingChange } from "@contracts/shifts";
import { SHIFT_PLACES, SHIFT_STATES, WAITING_CHANGES } from "@contracts/shifts";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { isoOfEpoch, MINUTE_S } from "@core/time";
import { Button, Group, Stack, Text } from "@mantine/core";
import { requiredTextArgument, textArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useClick } from "@shared/catalog/use-click";
import { useFormat } from "@shared/format";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { answerChange, askToChangeRule, askToExtend, extendShift } from "./api";

export const EXTEND_ACTION = "shift.extend";
const ACTIONS = { extend: EXTEND_ACTION, rule: "shift.rule", answer: "shift.change.answer" } as const;
const HOUR_S = 60 * MINUTE_S;
const PERSON_ACCEPTS = "Changes nothing by itself: the person is asked on the shift's page and accepts or declines it there.";

/** Seconds since the epoch, as a deadline may be named. */
const EPOCH_SECONDS = /^\d+$/;
const instantOf = (until: string): string => (EPOCH_SECONDS.test(until) ? isoOfEpoch(Number(until)) : until);

/** How an agent names the later deadline: the hours to add, or the moment. */
const extendRequest = (args: Readonly<Record<string, unknown>>): ExtendRequest => {
  if (typeof args.hours === "number") return { hours: args.hours };
  return { until: requiredTextArgument(args, "until") };
};

const ruleRequest = (args: Readonly<Record<string, unknown>>): RuleChangeRequest => {
  const rule = requiredTextArgument(args, "rule");
  const scope = args.scope === "project" ? "project" : "shift";
  return args.unset === true ? { rule, scope, unset: true } : { rule, scope, value: textArgument(args.value) };
};

/** One change in the person's language. */
const useChangeWords = () => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  return (change: WaitingChange): string => {
    if (change.kind === WAITING_CHANGES.extend) {
      return change.hours === null
        ? t("waitingChanges.until", { when: format.dateTime(instantOf(change.until ?? "")) })
        : t("waitingChanges.extend", { length: format.duration(change.hours * HOUR_S) });
    }
    const { rule, value, scope } = change;
    if (value === null) return t(`waitingChanges.unset.${scope}`, { rule });
    return t(`waitingChanges.set.${scope}`, { rule, value });
  };
};

/** The changes of a running shift that agents asked for: the person accepts or declines each. */
export const WaitingChanges = ({ shift, projectId }: Readonly<{ shift: ShiftDetail; projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const queryClient = useQueryClient();
  const words = useChangeWords();
  const { call, busy, error } = useClick();
  const live = shift.place === SHIFT_PLACES.live && shift.state === SHIFT_STATES.armed;
  const refresh = () => void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.shifts(projectId) });

  useAction(
    () => ({
      descriptor: {
        key: ACTIONS.extend,
        kind: ACTION_KINDS.preference,
        description: `Ask for a later deadline for the open shift. ${PERSON_ACCEPTS}`,
        arguments: {
          type: "object",
          properties: {
            hours: { type: "number", minimum: 1, description: "Whole hours to add to its deadline." },
            until: { type: "string", description: "Or the new deadline, as an ISO time with its offset." },
          },
          required: [],
          additionalProperties: false,
        },
      },
      isAvailable: () => live,
      run: async (args, _signal, onBehalf) => {
        const change = onBehalf.agent === null ? extendShift : askToExtend;
        const answer = await change(projectId, shift.id, extendRequest(args));
        refresh();
        return answer;
      },
    }),
    [projectId, shift.id, live],
  );

  useAction(
    () => ({
      descriptor: {
        key: ACTIONS.rule,
        kind: ACTION_KINDS.preference,
        description: `Ask for a change of one rule for the open shift or its project. ${PERSON_ACCEPTS}`,
        arguments: {
          type: "object",
          properties: {
            rule: { type: "string", description: "The rule's full name, such as elevation.daemons.policy." },
            value: { type: "string", description: "Its new value: the text itself, or JSON for a number, true or false, or a list." },
            unset: { type: "boolean", description: "Take its value out instead." },
            scope: { type: "string", enum: ["shift", "project"], description: "This shift only, or every shift of the project." },
          },
          required: ["rule", "scope"],
          additionalProperties: false,
        },
      },
      isAvailable: () => live,
      run: async (args) => {
        const answer = await askToChangeRule(projectId, shift.id, ruleRequest(args));
        refresh();
        return answer;
      },
    }),
    [projectId, shift.id, live],
  );

  useAction(
    () => ({
      descriptor: {
        key: ACTIONS.answer,
        kind: ACTION_KINDS.write,
        description: "Accept or decline a change of the open shift that an agent asked for.",
        arguments: {
          type: "object",
          properties: { changeId: { type: "string", description: "The change." }, accept: { type: "boolean", description: "Whether it is made." } },
          required: ["changeId", "accept"],
          additionalProperties: false,
        },
      },
      personOnly: true,
      isAvailable: () => shift.waitingChanges.length > 0,
      run: async (args) => {
        try {
          return await answerChange(projectId, shift.id, requiredTextArgument(args, "changeId"), { accept: args.accept === true });
        } finally {
          refresh();
        }
      },
    }),
    [projectId, shift.id, shift.waitingChanges.length],
  );

  if (shift.waitingChanges.length === 0 && error === null) return null;
  return (
    <Section title={t("waitingChanges.title")}>
      <Stack gap="md" data-testid="waiting-changes">
        {shift.waitingChanges.map((change) => (
          <Stack key={change.id} gap="xs">
            <Text size="sm">{words(change)}</Text>
            <Group gap="xs">
              <Button size="xs" loading={busy === ACTIONS.answer} onClick={() => { call(ACTIONS.answer, { changeId: change.id, accept: true }); }}>
                {t("waitingChanges.accept")}
              </Button>
              <Button size="xs" variant="default" disabled={busy !== null} onClick={() => { call(ACTIONS.answer, { changeId: change.id, accept: false }); }}>
                {t("waitingChanges.decline")}
              </Button>
            </Group>
          </Stack>
        ))}
        {shift.waitingChanges.length > 0 && <Text size="xs" c="dimmed">{t("waitingChanges.note")}</Text>}
        {error !== null && <StateView state={{ kind: "failed", message: error }} />}
      </Stack>
    </Section>
  );
};
