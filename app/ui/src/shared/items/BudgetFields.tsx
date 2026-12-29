import type { BudgetLimit, BudgetLimits } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Group, NumberInput, Stack, Text } from "@mantine/core";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { budgetProblem } from "./draft";
import classes from "./item-parts.module.css";

const MINUTE_S = 60;
const STEP_MINUTES = 15;
const STEP_TOKENS = 100_000;
const LEAST = 1;

/** A number from its box; null for an empty one. */
const numberOf = (value: string | number): number | null => (value === "" || !Number.isFinite(Number(value)) || Number(value) < LEAST ? null : Number(value));

/** One limit: how much working time, how many tokens, or both. */
const Limit = ({ name, limit, wrong, disabled, autoFocus, onChange }: Readonly<{ name: "soft" | "hard"; limit: BudgetLimit; wrong: "seconds" | "tokens" | null; disabled: boolean; autoFocus: boolean; onChange: (limit: BudgetLimit) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  // As typed: a box that is emptied to type another number stays empty meanwhile.
  const [minutes, setMinutes] = useState<string | number>(limit.seconds === null ? "" : limit.seconds / MINUTE_S);
  const [tokens, setTokens] = useState<string | number>(limit.tokens ?? "");
  const title = t(`item.budget.${name}`);
  const shared = { size: "sm", readOnly: disabled, min: LEAST, clampBehavior: "blur", allowNegative: false } as const;
  return (
    <Stack gap={6} role="group" aria-label={title} className={classes.limit}>
      <div>
        <Text size="sm" fw={500}>{title}</Text>
        <Text size="xs" c="dimmed">{t(`item.budget.${name}Says`)}</Text>
      </div>
      <Group gap="xs" wrap="wrap" align="flex-start">
        <NumberInput
          {...shared}
          className={classes.number}
          aria-label={t("item.budget.timeOf", { limit: title })}
          placeholder={t("item.budget.noTime")}
          suffix={` ${t("item.budget.minutes")}`}
          step={STEP_MINUTES}
          decimalScale={1}
          value={minutes}
          error={wrong === "seconds"}
          autoFocus={autoFocus}
          onChange={(value) => {
            setMinutes(value);
            const typed = numberOf(value);
            onChange({ ...limit, seconds: typed === null ? null : Math.round(typed * MINUTE_S) });
          }}
        />
        <NumberInput
          {...shared}
          className={classes.number}
          aria-label={t("item.budget.tokensOf", { limit: title })}
          placeholder={t("item.budget.noTokens")}
          suffix={` ${t("item.budget.tokens")}`}
          step={STEP_TOKENS}
          allowDecimal={false}
          thousandSeparator
          value={tokens}
          error={wrong === "tokens"}
          onChange={(value) => {
            setTokens(value);
            onChange({ ...limit, tokens: numberOf(value) });
          }}
        />
      </Group>
    </Stack>
  );
};

/** The most an item may use: a soft limit, where its agent is asked to wrap up, and a hard one, where it stops. */
export const BudgetFields = ({ value, unread, disabled, autoFocus, onChange }: Readonly<{ value: BudgetLimits; /** The words of a budget nobody can read. */ unread: string | null; disabled: boolean; autoFocus: boolean; onChange: (value: BudgetLimits) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const wrong = budgetProblem(value);
  return (
    <Stack gap="xs">
      {unread !== null && <Text size="xs" c="orange" role="status">{t("item.budget.unread", { words: unread })}</Text>}
      <div className={classes.limits}>
        {(["soft", "hard"] as const).map((name) => (
          <Limit key={name} name={name} limit={value[name]} wrong={wrong} disabled={disabled} autoFocus={autoFocus && name === "soft"} onChange={(limit) => { onChange({ ...value, [name]: limit }); }} />
        ))}
      </div>
      {wrong !== null && <Text size="xs" c="red" role="alert">{t("item.budget.order")}</Text>}
    </Stack>
  );
};
