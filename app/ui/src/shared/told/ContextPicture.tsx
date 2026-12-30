import { TOLD_KINDS, type ToldEntry, type ToldKind } from "@contracts/told";
import { NAMESPACES } from "@core/constants";
import { Group, Stack, Text, Tooltip, UnstyledButton } from "@mantine/core";
import { useElementSize } from "@mantine/hooks";
import { useFormat } from "@shared/format";
import { FIELDSET_RESET } from "@shared/ui/fieldset";
import { Folded } from "@shared/ui/Folded";
import { useTranslation } from "react-i18next";
import classes from "./context-picture.module.css";
import { type ContextBlock, contextBlocks } from "./context-map";
import { entryKey, HOLDS, holdOf, takesRoom, tokensOf } from "./standing";
import { useEntryName } from "./use-entry-name";

/** The picture's shape until its own size is known. */
const ASPECT = 2.4;
/** How many of the parts read only when needed show before the rest is asked for. */
const LATER_SHOWN = 8;

interface PictureProps {
  readonly entries: readonly ToldEntry[];
  readonly onOpen: (entry: ToldEntry) => void;
  /** Shows the parts of one kind by name. */
  readonly onKind: (kind: ToldKind) => void;
}

/** One block: a part opens as it does in the list, and small ones that stand together open their kind there. */
const Block = ({ block, total, onOpen, onKind }: Readonly<{ block: ContextBlock; total: number } & Omit<PictureProps, "entries">>) => {
  const { t } = useTranslation(NAMESPACES.told);
  const format = useFormat();
  const nameOf = useEntryName();
  const { box, entries, hold, kind, tokens } = block;
  const [first, ...others] = entries;
  if (first === undefined) return null;
  const alone = others.length === 0;
  const name = alone ? nameOf(first) : t("picture.together", { count: entries.length, kind: t(`kinds.${kind}`) });
  const share = t("picture.share", { tokens: format.compact(tokens), percent: format.percent(tokens / total) });
  const said = alone ? [name, share, t(`standings.${first.standing}`)] : [name, share];
  return (
    <Tooltip.Floating label={<>{said.map((line) => <div key={line}>{line}</div>)}</>}>
      <UnstyledButton
        className={classes.block}
        data-testid="context-block"
        data-kind={kind}
        data-hold={hold}
        aria-label={said.join(", ")}
        style={{ insetInlineStart: `${String(box.x)}%`, top: `${String(box.y)}%`, width: `${String(box.width)}%`, height: `${String(box.height)}%` }}
        onClick={() => { if (alone) onOpen(first); else onKind(kind); }}
      >
        <span className={classes.fill}>
          <span className={classes.name}><bdi>{name}</bdi></span>
          <span className={classes.size}>{format.compact(tokens)}</span>
        </span>
      </UnstyledButton>
    </Tooltip.Floating>
  );
};

/** One way the agent has its parts: how it looks in the picture, and how much stands that way. */
const HoldLine = ({ hold, entries }: Readonly<{ hold: ContextBlock["hold"]; entries: readonly ToldEntry[] }>) => {
  const { t } = useTranslation(NAMESPACES.told);
  const format = useFormat();
  return (
    <div className={classes.holding} data-testid="context-hold" data-hold={hold}>
      <span className={classes.sample} data-hold={hold} aria-hidden />
      <div>
        <Text size="sm" fw={600}>{t(`hold.${hold}`)}</Text>
        <Text size="xs" c="dimmed">{t("picture.parts", { count: entries.length, tokens: format.compact(tokensOf(entries)) })}</Text>
      </div>
    </div>
  );
};

/** What fills the agent's context, drawn to scale: a block for each part, coloured by what it is, striped where it was shortened, with what waits to be read under it. */
export const ContextPicture = ({ entries, onOpen, onKind }: PictureProps) => {
  const { t } = useTranslation(NAMESPACES.told);
  const format = useFormat();
  const nameOf = useEntryName();
  const { ref, width, height } = useElementSize();
  const total = tokensOf(entries.filter(takesRoom));
  const blocks = contextBlocks(entries, width > 0 && height > 0 ? width / height : ASPECT);
  const later = entries.filter((entry) => holdOf(entry) === HOLDS.later).sort((left, right) => right.tokens - left.tokens);
  const kinds = Object.values(TOLD_KINDS).filter((kind) => entries.some((entry) => entry.kind === kind));
  return (
    <Stack gap="md" data-testid="context-picture">
      <div className={classes.holdings}>
        {Object.values(HOLDS).map((hold) => <HoldLine key={hold} hold={hold} entries={entries.filter((entry) => holdOf(entry) === hold)} />)}
      </div>
      {total > 0 && (
        <fieldset style={FIELDSET_RESET} aria-label={t("picture.label")}>
          {/* The blocks are placed by percentages, which a fieldset does not measure by its own height. */}
          <div ref={ref} className={classes.picture}>
            {blocks.map((block) => <Block key={block.key} block={block} total={total} onOpen={onOpen} onKind={onKind} />)}
          </div>
        </fieldset>
      )}
      <Group gap="xs" role="group" aria-label={t("picture.kinds")}>
        {kinds.map((kind) => (
          <UnstyledButton key={kind} className={classes.kind} data-kind={kind} onClick={() => { onKind(kind); }}>
            <span className={classes.swatch} aria-hidden />
            {t(`kinds.${kind}`)}
            <Text span inherit c="dimmed">{format.compact(tokensOf(entries.filter((entry) => entry.kind === kind && takesRoom(entry))))}</Text>
          </UnstyledButton>
        ))}
      </Group>
      {later.length > 0 && (
        <Stack gap={6}>
          <Text size="sm" fw={600}>{t("hold.later")}</Text>
          <Group gap={6}>
            <Folded items={later} rows={LATER_SHOWN}>
              {(entry) => (
                <Tooltip key={entryKey(entry)} label={t(`standings.${entry.standing}`)}>
                  <UnstyledButton className={classes.waits} data-kind={entry.kind} data-testid="context-later" onClick={() => { onOpen(entry); }}>
                    <span className={classes.swatch} aria-hidden />
                    <span className={classes.waitsName} dir="auto">{nameOf(entry)}</span>
                    <Text span inherit c="dimmed">{format.compact(entry.tokens)}</Text>
                  </UnstyledButton>
                </Tooltip>
              )}
            </Folded>
          </Group>
        </Stack>
      )}
    </Stack>
  );
};
