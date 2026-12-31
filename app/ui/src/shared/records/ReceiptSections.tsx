import { CRITERION_ANSWERS } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Badge, Group, Spoiler, Stack, Text, Tooltip } from "@mantine/core";
import type { BlockContext } from "@shared/markdown/Blocks";
import { Blocks } from "@shared/markdown/Blocks";
import { InlineRuns } from "@shared/markdown/InlineText";
import type { Block, ListItem } from "@shared/markdown/parse";
import { plainText } from "@shared/markdown/parse";
import { ListRow } from "@shared/ui/listed";
import { withKeys } from "@shared/ui/keys";
import { IconCircleCheckFilled, IconCircleDashed, IconCircleXFilled, IconFile, IconGitCommit } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { byCategory } from "./check-categories";
import { CheckBadge } from "./GateChecks";
import type { AnsweredCriterion } from "./receipt-parts";
import { isCommit, statedChecks } from "./receipt-parts";

/** The checks the receipt lists, by category: each with its command, what the receipt says, its time and its output folded away. */
export const StatedChecks = ({ blocks, context }: Readonly<{ blocks: readonly Block[]; context: BlockContext }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { checks, notes } = statedChecks(blocks);
  return (
    <Stack gap="sm">
      {byCategory(checks, (check) => check.command ?? plainText(check.said)).map(([category, own]) => (
        <Stack key={category} gap={6} data-category={category}>
          <Text size="xs" c="dimmed" tt="uppercase" fw={500}>
            {t(`checks.categories.${category}`)}
          </Text>
          {withKeys(own, (check) => check.command ?? plainText(check.said)).map(({ key, item: check }) => (
            <Stack key={key} gap={4} data-testid="stated-check">
              <Group gap="xs" wrap="nowrap" justify="space-between" align="flex-start">
                <Text size="sm" style={{ overflowWrap: "anywhere" }}>
                  <InlineRuns inline={check.said} context={context} />
                </Text>
                <Group gap={6} wrap="nowrap" style={{ flex: "none" }}>
                  {check.duration !== null && (
                    <Text size="xs" c="dimmed" style={{ fontVariantNumeric: "tabular-nums" }}>
                      <bdi>{check.duration}</bdi>
                    </Text>
                  )}
                  {check.stated !== null && (
                    <Tooltip label={t("checks.stated")}>
                      <span>
                        <CheckBadge result={check.stated} stated />
                      </span>
                    </Tooltip>
                  )}
                </Group>
              </Group>
              {check.output.length > 0 && (
                <Spoiler maxHeight={0} showLabel={t("checks.showOutput")} hideLabel={t("checks.hideOutput")}>
                  <Blocks blocks={check.output} context={context} />
                </Spoiler>
              )}
            </Stack>
          ))}
        </Stack>
      ))}
      {notes.length > 0 && <Blocks blocks={notes} context={context} />}
    </Stack>
  );
};

/** The lines of a section as rows, one a decision or a snag; anything that is not a list stays text. */
export const Cards = ({ blocks, context }: Readonly<{ blocks: readonly Block[]; context: BlockContext }>) => (
  <Stack gap="xs">
    {withKeys(blocks, (block) => JSON.stringify(block)).map(({ key, item: block }) =>
      block.kind === "list" ? (
        withKeys(block.items, (item) => JSON.stringify(item)).map(({ key: itemKey, item }) => (
          <ListRow key={`${key}-${itemKey}`} testId="receipt-card">
            <Text size="sm" style={{ overflowWrap: "anywhere" }}>
              <InlineRuns inline={item.inline} context={context} />
            </Text>
            {item.children.length > 0 && <Blocks blocks={item.children} context={context} gap={4} />}
          </ListRow>
        ))
      ) : (
        <Blocks key={key} blocks={[block]} context={context} />
      ),
    )}
  </Stack>
);

/** Some steps as numbered lists, whether the receipt numbered them or not. With no list at all, each block is a step; beside one, it is words around the steps. */
const numbered = (blocks: readonly Block[]): readonly Block[] => {
  if (blocks.some((block) => block.kind === "list")) return blocks.map((block) => (block.kind === "list" ? { ...block, ordered: true } : block));
  const items = blocks.map((block): ListItem => (block.kind === "paragraph" ? { checked: null, inline: block.inline, children: [] } : { checked: null, inline: [], children: [block] }));
  return [{ kind: "list", ordered: true, start: 1, items }];
};

/** The steps to see the result working. */
export const Steps = ({ blocks, context }: Readonly<{ blocks: readonly Block[]; context: BlockContext }>) => (
  <div data-testid="receipt-steps">
    <Blocks blocks={numbered(blocks)} context={context} />
  </div>
);

/** The lines of a block the outputs list, each with what stands under it: each item of a list, a paragraph as one line, nothing of any other block. */
const outputLines = (block: Block): readonly Pick<ListItem, "inline" | "children">[] => {
  if (block.kind === "list") return block.items;
  return block.kind === "paragraph" ? [{ inline: block.inline, children: [] }] : [];
};

/** What the item left behind: each commit by its hash, each file by its path, each link where it leads. */
export const Outputs = ({ blocks, context }: Readonly<{ blocks: readonly Block[]; context: BlockContext }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const lines = blocks.flatMap(outputLines);
  const other = blocks.filter((block) => block.kind !== "list" && block.kind !== "paragraph");
  return (
    <Stack gap={6} data-testid="receipt-outputs">
      {withKeys(lines, (line) => JSON.stringify(line)).map(({ key, item: line }) => {
        const commit = line.inline.find((shift) => shift.kind === "code" && isCommit(shift.text));
        return (
          <Group key={key} gap="xs" wrap="nowrap" align="flex-start" data-output={commit === undefined ? "file" : "commit"}>
            {commit === undefined ? <IconFile size={16} style={{ flex: "none", marginTop: 2 }} /> : <IconGitCommit size={16} style={{ flex: "none", marginTop: 2 }} aria-label={t("receipt.commit")} />}
            <Stack gap={4} style={{ minWidth: 0 }}>
              <Text size="sm" style={{ overflowWrap: "anywhere" }}>
                <InlineRuns inline={line.inline} context={context} />
              </Text>
              {line.children.length > 0 && <Blocks blocks={line.children} context={context} gap={4} />}
            </Stack>
          </Group>
        );
      })}
      {other.length > 0 && <Blocks blocks={other} context={context} />}
    </Stack>
  );
};

const CRITERION_COLOURS = { [CRITERION_ANSWERS.met]: "teal", [CRITERION_ANSWERS.notMet]: "red", [CRITERION_ANSWERS.notChecked]: "gray" } as const;

const CRITERION_ICONS = { [CRITERION_ANSWERS.met]: IconCircleCheckFilled, [CRITERION_ANSWERS.notMet]: IconCircleXFilled, [CRITERION_ANSWERS.notChecked]: IconCircleDashed } as const;

const useCriterionText = () => {
  const { t } = useTranslation(NAMESPACES.shifts);
  return ({ number, text }: AnsweredCriterion): string => (text === "" ? t("receipt.criteria.numbered", { number }) : `${String(number)}. ${text}`);
};

/** What the item promised as a checklist: a mark and the criterion, and for one that is not met also why. What shows the met ones is in the receipt. */
export const CriteriaList = ({ criteria, context }: Readonly<{ criteria: readonly AnsweredCriterion[]; context: BlockContext }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const textOf = useCriterionText();
  return (
    <Stack gap="sm" component="ul" m={0} p={0} style={{ listStyle: "none" }}>
      {criteria.map((criterion) => {
        const Icon = CRITERION_ICONS[criterion.answer];
        const answer = t(`receipt.criteria.${criterion.answer}`);
        const isMet = criterion.answer === CRITERION_ANSWERS.met;
        return (
          <Group key={criterion.number} component="li" gap="sm" wrap="nowrap" align="flex-start" data-testid="receipt-criterion" data-answer={criterion.answer}>
            <Icon size={20} color={`var(--mantine-color-${CRITERION_COLOURS[criterion.answer]}-6)`} style={{ flex: "none" }} role="img" aria-label={answer} />
            <Stack gap={2} miw={0}>
              <Text size="sm" style={{ overflowWrap: "anywhere" }}><bdi>{textOf(criterion)}</bdi></Text>
              {!isMet && (
                <Text size="xs" c="dimmed" style={{ overflowWrap: "anywhere" }}>
                  {answer}
                  {criterion.proof.length > 0 && <>{" · "}<InlineRuns inline={criterion.proof} context={context} /></>}
                </Text>
              )}
            </Stack>
          </Group>
        );
      })}
    </Stack>
  );
};

/** What the item promised, one line for each criterion: the answer, the criterion, and what shows it. The section's other words, its `notes`, stand below. */
export const Criteria = ({ criteria, notes, context }: Readonly<{ criteria: readonly AnsweredCriterion[]; notes: readonly Block[]; context: BlockContext }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const textOf = useCriterionText();
  return (
    <Stack gap="xs" data-testid="receipt-criteria">
      {criteria.map((criterion) => (
        <Group key={criterion.number} gap="xs" wrap="nowrap" align="flex-start" data-testid="receipt-criterion" data-answer={criterion.answer}>
          <Badge variant="light" color={CRITERION_COLOURS[criterion.answer]} style={{ flex: "none" }}>
            {t(`receipt.criteria.${criterion.answer}`)}
          </Badge>
          <Stack gap={2} style={{ minWidth: 0 }}>
            <Text size="sm" style={{ overflowWrap: "anywhere" }}>
              <bdi>{textOf(criterion)}</bdi>
            </Text>
            {criterion.proof.length > 0 && (
              <Text size="xs" c="dimmed" style={{ overflowWrap: "anywhere" }} data-testid="criterion-proof">
                <InlineRuns inline={criterion.proof} context={context} />
              </Text>
            )}
            {criterion.more.length > 0 && <Blocks blocks={criterion.more} context={context} gap={4} />}
          </Stack>
        </Group>
      ))}
      {notes.length > 0 && <Blocks blocks={notes} context={context} />}
    </Stack>
  );
};
