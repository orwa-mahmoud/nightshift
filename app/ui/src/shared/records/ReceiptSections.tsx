import { CRITERION_ANSWERS } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Badge, Group, List, Paper, Spoiler, Stack, Text, Tooltip } from "@mantine/core";
import type { BlockContext } from "@shared/markdown/Blocks";
import { Blocks } from "@shared/markdown/Blocks";
import { InlineRuns } from "@shared/markdown/InlineText";
import type { Block, Inline } from "@shared/markdown/parse";
import { plainText } from "@shared/markdown/parse";
import { withKeys } from "@shared/ui/keys";
import { IconFile, IconGitCommit } from "@tabler/icons-react";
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

/** The lines of a section as cards, one a decision or a snag; anything that is not a list stays text. */
export const Cards = ({ blocks, context }: Readonly<{ blocks: readonly Block[]; context: BlockContext }>) => (
  <Stack gap="xs">
    {withKeys(blocks, (block) => JSON.stringify(block)).map(({ key, item: block }) =>
      block.kind === "list" ? (
        withKeys(block.items, (item) => JSON.stringify(item)).map(({ key: itemKey, item }) => (
          <Paper key={`${key}-${itemKey}`} withBorder radius="md" p="sm" data-testid="receipt-card">
            <Text size="sm" style={{ overflowWrap: "anywhere" }}>
              <InlineRuns inline={item.inline} context={context} />
            </Text>
            {item.children.length > 0 && <Blocks blocks={item.children} context={context} gap={4} />}
          </Paper>
        ))
      ) : (
        <Blocks key={key} blocks={[block]} context={context} />
      ),
    )}
  </Stack>
);

/** The steps to see the result working, numbered, whether the receipt numbered them or not. */
export const Steps = ({ blocks, context }: Readonly<{ blocks: readonly Block[]; context: BlockContext }>) => {
  const steps = blocks.flatMap((block): { inline: readonly Inline[]; children: readonly Block[] }[] => {
    if (block.kind === "list") return block.items.map((item) => ({ inline: item.inline, children: item.children }));
    return block.kind === "paragraph" ? [{ inline: block.inline, children: [] }] : [{ inline: [], children: [block] }];
  });
  return (
    <List type="ordered" size="sm" spacing="xs" data-testid="receipt-steps">
      {withKeys(steps, (step) => JSON.stringify(step)).map(({ key, item: step }) => (
        <List.Item key={key}>
          <InlineRuns inline={step.inline} context={context} />
          {step.children.length > 0 && <Blocks blocks={step.children} context={context} gap={4} />}
        </List.Item>
      ))}
    </List>
  );
};

/** The lines of a block the outputs list: each item of a list, a paragraph as one line, nothing of any other block. */
const outputLines = (block: Block): (readonly Inline[])[] => {
  if (block.kind === "list") return block.items.map((item) => item.inline);
  return block.kind === "paragraph" ? [block.inline] : [];
};

/** What the item left behind: each commit by its hash, each file by its path, each link where it leads. */
export const Outputs = ({ blocks, context }: Readonly<{ blocks: readonly Block[]; context: BlockContext }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const lines = blocks.flatMap(outputLines);
  const other = blocks.filter((block) => block.kind !== "list" && block.kind !== "paragraph");
  return (
    <Stack gap={6} data-testid="receipt-outputs">
      {withKeys(lines, (line) => JSON.stringify(line)).map(({ key, item: line }) => {
        const commit = line.find((shift) => shift.kind === "code" && isCommit(shift.text));
        return (
          <Group key={key} gap="xs" wrap="nowrap" align="flex-start" data-output={commit === undefined ? "file" : "commit"}>
            {commit === undefined ? <IconFile size={16} style={{ flex: "none", marginTop: 2 }} /> : <IconGitCommit size={16} style={{ flex: "none", marginTop: 2 }} aria-label={t("receipt.commit")} />}
            <Text size="sm" style={{ overflowWrap: "anywhere" }}>
              <InlineRuns inline={line} context={context} />
            </Text>
          </Group>
        );
      })}
      {other.length > 0 && <Blocks blocks={other} context={context} />}
    </Stack>
  );
};

const CRITERION_COLOURS = { [CRITERION_ANSWERS.met]: "teal", [CRITERION_ANSWERS.notMet]: "red", [CRITERION_ANSWERS.notChecked]: "gray" } as const;

/** What the item promised, one line for each criterion: the answer, the criterion, and what shows it. */
export const Criteria = ({ criteria, context }: Readonly<{ criteria: readonly AnsweredCriterion[]; context: BlockContext }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  return (
    <Stack gap="xs" data-testid="receipt-criteria">
      {criteria.map((criterion) => (
        <Group key={criterion.number} gap="xs" wrap="nowrap" align="flex-start" data-testid="receipt-criterion" data-answer={criterion.answer}>
          <Badge variant="light" color={CRITERION_COLOURS[criterion.answer]} style={{ flex: "none" }}>
            {t(`receipt.criteria.${criterion.answer}`)}
          </Badge>
          <Stack gap={2} style={{ minWidth: 0 }}>
            <Text size="sm" style={{ overflowWrap: "anywhere" }}>
              {criterion.text === "" ? t("receipt.criteria.numbered", { number: criterion.number }) : <bdi>{`${String(criterion.number)}. ${criterion.text}`}</bdi>}
            </Text>
            {criterion.proof.length > 0 && (
              <Text size="xs" c="dimmed" style={{ overflowWrap: "anywhere" }} data-testid="criterion-proof">
                <InlineRuns inline={criterion.proof} context={context} />
              </Text>
            )}
          </Stack>
        </Group>
      ))}
    </Stack>
  );
};
