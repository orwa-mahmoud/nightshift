import { NAMESPACES } from "@core/constants";
import { scaledText, TYPE_SCALE } from "@core/theme";
import { Text } from "@mantine/core";
import { useHostName } from "@shared/agents/use-host-name";
import { useFormat } from "@shared/format";
import { useTranslation } from "react-i18next";
import { allTokens, type ModelTotal, sumOfModels, type WorkedAs } from "./shift-insights";
import classes from "./shift.module.css";

const PERCENT = 100;

/** The kinds of tokens, in the order every row and total shows them. */
const TOKEN_KINDS = ["input", "cacheWrite", "cacheRead", "output"] as const;

/** What an agent told that no figure can hold, said once and in plain words. */
const Missing = ({ says }: Readonly<{ says: readonly string[] }>) =>
  says.length === 0 ? null : (
    <Text size="xs" c="dimmed" className={classes.wholeLine} data-testid="tokens-missing">
      {says.join(" ")}
    </Text>
  );

/** The tokens of the whole shift: the total, and each kind added up over every agent and model. A total that misses some agents says so. Nothing for a shift that recorded none. */
export const ShiftTokens = ({ models }: Readonly<{ models: readonly ModelTotal[] }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const sum = sumOfModels(models);
  const total = allTokens(sum);
  if (total === 0) return null;
  return (
    <div className={classes.tokens} data-testid="shift-tokens">
      <Text size="xs" c="dimmed" className={classes.wholeLine}>{t("hero.tokens")}</Text>
      <Text fz={scaledText(TYPE_SCALE.figure)} fw={600} title={format.number(total)}>{format.compact(total)}</Text>
      <dl className={classes.kinds}>
        {TOKEN_KINDS.map((kind) => (
          <div key={kind} data-kind={kind}>
            <dt>{t(`receipt.tokens.${kind}`)}</dt>
            <dd title={format.number(sum.tokens[kind])}>{format.compact(sum.tokens[kind])}</dd>
          </div>
        ))}
      </dl>
      <Missing says={[...(sum.unsplit > 0 ? [t("hero.unsplit", { amount: format.compact(sum.unsplit) })] : []), ...(sum.untold > 0 ? [t("hero.untold", { count: sum.untold })] : [])]} />
    </div>
  );
};

interface ModelsProps {
  readonly models: readonly ModelTotal[];
  /** The run the page is of, and what it is called. */
  readonly own: Readonly<{ role: WorkedAs; said: string }>;
}

/** The models that worked a shift, one under the other: the same kind of number stands in the same column for each, and a bar of one length for all shows how long each worked. */
export const ShiftModelsTable = ({ models, own }: ModelsProps) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const hostName = useHostName();
  const format = useFormat();
  const longest = Math.max(1, ...models.map((model) => model.seconds));
  const { untimed } = sumOfModels(models);
  /** A figure, or a dash for one nobody recorded. */
  const cell = (key: string, label: string, value: string | null, exact?: string) => (
    <span key={key} role="cell" className={classes.figure} data-label={label} data-column={key} title={value === null ? t("notRecorded") : exact}>
      {value ?? "—"}
    </span>
  );
  return (
    <div className={classes.modelsRoom}>
      <div role="table" aria-label={t("hero.agents")} className={classes.models}>
        <div role="row" className={classes.modelsHead}>
          {[t("columns.models"), t("listColumns.time"), ...TOKEN_KINDS.map((kind) => t(`receipt.tokens.${kind}`)), t("hero.total")].map((name) => <span key={name} role="columnheader">{name}</span>)}
        </div>
        {models.map((model) => {
          const total = allTokens(model);
          // No tokens counted after real work means none were recorded, not that none were used.
          const told = total > 0;
          const who = model.as.map(({ role, count }) => (role === own.role ? own.said : t(`atWork.roles.${role}`, { count })));
          return (
            <div key={model.key} role="row" className={classes.model} data-testid="model-row">
              <span role="rowheader" className={classes.modelName}>
                <span className={classes.swatch} style={{ background: model.colour }} />
                <Text fw={600} size="sm" truncate dir="auto" title={model.name ?? undefined}>{model.name ?? t("modelNotRecorded")}</Text>
              </span>
              {cell("time", t("listColumns.time"), model.seconds > 0 ? format.duration(model.seconds) : null)}
              {TOKEN_KINDS.map((kind) => cell(kind, t(`receipt.tokens.${kind}`), told ? format.compact(model.tokens[kind]) : null, format.number(model.tokens[kind])))}
              {cell("total", t("hero.total"), told ? format.compact(total) : null, format.number(total))}
              <span className={classes.modelMore}>
                <Text component="span" size="xs" c="dimmed">{[hostName(model.place), ...who].join(" · ")}</Text>
                <span className={classes.track} aria-hidden>
                  <span className={classes.fill} style={{ width: `${String((model.seconds / longest) * PERCENT)}%`, background: model.colour }} />
                </span>
              </span>
            </div>
          );
        })}
      </div>
      <Missing says={untimed > 0 ? [t("hero.untimed", { count: untimed })] : []} />
    </div>
  );
};
