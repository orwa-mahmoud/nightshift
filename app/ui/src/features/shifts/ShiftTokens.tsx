import { classNames } from "@core/class-names";
import { NAMESPACES } from "@core/constants";
import { Button, ColorSwatch, getThemeColor, Group, RingProgress, Stack, Text, useMantineTheme } from "@mantine/core";
import { useHostName } from "@shared/agents/use-host-name";
import { useFormat } from "@shared/format";
import { Dialog } from "@shared/ui/Dialog";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { allTokens, type ModelTotal, sumOfModels, type WorkedAs } from "./shift-insights";
import classes from "./shift.module.css";

const PERCENT = 100;

const SWATCH = 9;

/** A figure of more characters than this, such as one with its unit as a word, is written smaller to stay inside the ring. */
const SHORT_FIGURE = 6;

/** The kinds of tokens, in the order every row and total shows them. */
const TOKEN_KINDS = ["input", "cacheWrite", "cacheRead", "output"] as const;

/** The colour of each kind of tokens, in the ring and beside its name. */
const KIND_COLOURS = { input: "blue.6", cacheWrite: "violet.5", cacheRead: "cyan.5", output: "orange.6" } as const satisfies Record<(typeof TOKEN_KINDS)[number], string>;

/** The rings at the top of a shift are of one size: its items, and its tokens beside them. */
export const RING = { size: 116, thickness: 12 } as const;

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
  const theme = useMantineTheme();
  const sum = sumOfModels(models);
  const total = allTokens(sum);
  if (total === 0) return null;
  const said = format.compact(total);
  return (
    <div className={classes.tokens} data-testid="shift-tokens">
      <Stack gap={6} align="center" className={classes.ring}>
        <RingProgress
          {...RING}
          sections={TOKEN_KINDS.map((kind) => ({ value: (sum.tokens[kind] / total) * PERCENT, color: KIND_COLOURS[kind] }))}
          label={<Text className={classes.count} fw={700} fz={said.length > SHORT_FIGURE ? "sm" : "lg"} title={format.number(total)}>{said}</Text>}
        />
        <Text size="sm" fw={600}>{t("hero.tokens")}</Text>
      </Stack>
      <dl className={classes.kinds} aria-label={t("hero.tokens")}>
        {TOKEN_KINDS.map((kind) => (
          <div key={kind} data-kind={kind}>
            <dt><ColorSwatch size={SWATCH} color={getThemeColor(KIND_COLOURS[kind], theme)} withShadow={false} aria-hidden />{t(`receipt.tokens.${kind}`)}</dt>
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

/** The most models the card shows, so it stays as short as the cards beside it. */
const BESIDE = 2;

/** Wide enough for each model to take one line of the table. */
const TABLE_WIDTH = 1000;

/** The first of the models that worked a shift, or every one of them with their sum, one under the other: the same kind of number stands in the same column for each, and a bar of one length for all shows how long each worked. */
const ModelsTable = ({ models, own, first }: ModelsProps & { readonly first?: number }) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const hostName = useHostName();
  const format = useFormat();
  const longest = Math.max(1, ...models.map((model) => model.seconds));
  const shown = models.slice(0, first);
  const { untimed } = sumOfModels(shown);
  const sum = sumOfModels(models);
  /** A figure, or a dash for one nobody recorded. */
  const cell = (key: string, label: string, value: string | null, exact?: string) => (
    <td key={key} className={classes.figure} data-label={label} data-column={key} title={value === null ? t("notRecorded") : exact}>
      {value ?? "—"}
    </td>
  );
  return (
    <div className={classes.modelsRoom}>
      <table aria-label={t("hero.agents")} className={classes.models}>
        <thead>
        <tr className={classes.modelsHead}>
          {[t("columns.models"), t("listColumns.time"), ...TOKEN_KINDS.map((kind) => t(`receipt.tokens.${kind}`)), t("hero.total")].map((name) => <th key={name} scope="col">{name}</th>)}
        </tr>
        </thead>
        <tbody>
        {shown.map((model) => {
          const total = allTokens(model);
          // No tokens counted after real work means none were recorded, not that none were used.
          const told = total > 0;
          const who = model.as.map(({ role, count }) => (role === own.role ? own.said : t(`atWork.roles.${role}`, { count })));
          return (
            <tr key={model.key} className={classes.model} data-testid="model-row">
              <th scope="row" className={classes.modelName}>
                <span className={classes.swatch} style={{ background: model.colour }} />
                <Text fw={600} size="sm" truncate dir="auto" title={model.name ?? undefined}>{model.name ?? t("modelNotRecorded")}</Text>
              </th>
              {cell("time", t("listColumns.time"), model.seconds > 0 ? format.duration(model.seconds) : null)}
              {TOKEN_KINDS.map((kind) => cell(kind, t(`receipt.tokens.${kind}`), told ? format.compact(model.tokens[kind]) : null, format.number(model.tokens[kind])))}
              {cell("total", t("hero.total"), told ? format.compact(total) : null, format.number(total))}
              <td className={classes.modelMore}>
                <Text component="span" size="xs" c="dimmed">{[hostName(model.place), ...who].join(" · ")}</Text>
                <span className={classes.track} aria-hidden>
                  <span className={classes.fill} style={{ width: `${String((model.seconds / longest) * PERCENT)}%`, background: model.colour }} />
                </span>
              </td>
            </tr>
          );
        })}
        </tbody>
        {first === undefined && allTokens(sum) > 0 && (
          <tfoot>
            <tr className={classNames(classes.model, classes.whole)} data-testid="models-sum">
              <th scope="row" className={classes.modelName}><Text fw={600} size="sm">{t("hero.tokens")}</Text></th>
              {/* The agents worked side by side, so their times add up to nothing the shift took. */}
              <td className={classes.figure} />
              {TOKEN_KINDS.map((kind) => cell(kind, t(`receipt.tokens.${kind}`), format.compact(sum.tokens[kind]), format.number(sum.tokens[kind])))}
              {cell("total", t("hero.total"), format.compact(allTokens(sum)), format.number(allTokens(sum)))}
            </tr>
          </tfoot>
        )}
      </table>
      <Missing says={untimed > 0 ? [t("hero.untimed", { count: untimed })] : []} />
    </div>
  );
};

/** The models that worked a shift: the ones that used the most, and where there are more, the whole table in a dialog. At the foot of the card, what stands beside the way to it. */
export const ShiftModels = ({ models, own, beside }: ModelsProps & { readonly beside: ReactNode }) => {
  const { t } = useTranslation([NAMESPACES.shifts, NAMESPACES.common]);
  const [opened, setOpened] = useState(false);
  return (
    <>
      {models.length > 0 && <ModelsTable models={models} own={own} first={BESIDE} />}
      {(models.length > BESIDE || beside !== null) && (
        <div className={classes.foot}>
          <Group justify="space-between" gap="xs">
            {beside}
            {models.length > BESIDE && (
              <Button variant="light" size="xs" ms="auto" aria-haspopup="dialog" onClick={() => { setOpened(true); }}>
                {t("longText.all", { ns: NAMESPACES.common, count: models.length })}
              </Button>
            )}
          </Group>
        </div>
      )}
      <Dialog opened={opened} onClose={() => { setOpened(false); }} title={t("hero.agents")} size={TABLE_WIDTH}>
        <ModelsTable models={models} own={own} />
      </Dialog>
    </>
  );
};
