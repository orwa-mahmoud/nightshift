import type { CheckResult, GateCheck, ShiftItem } from "@contracts/shifts";
import { CHECK_RESULTS } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Badge, Code, Group, Stack, Table, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { InlineText } from "@shared/markdown/InlineText";
import { useTranslation } from "react-i18next";
import { byCategory } from "./check-categories";
import { isoOfEpoch } from "@core/time";


export const CHECK_COLOURS: Readonly<Record<CheckResult, string>> = {
  [CHECK_RESULTS.passed]: "teal",
  [CHECK_RESULTS.failed]: "red",
  [CHECK_RESULTS.skipped]: "gray",
  [CHECK_RESULTS.pending]: "blue",
  [CHECK_RESULTS.unavailable]: "orange",
  [CHECK_RESULTS.notVerified]: "yellow",
};

/** A check's result as a badge; a result that is only the receipt's own word is drawn as an outline. */
export const CheckBadge = ({ result, stated = false }: Readonly<{ result: CheckResult; stated?: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  return (
    <Badge variant={stated ? "outline" : "light"} color={CHECK_COLOURS[result]} style={{ flex: "none" }} data-result={result}>
      {t(`checks.results.${result}`)}
    </Badge>
  );
};

/** Every attempt of one check, oldest first: when it ran, how it ended, its exit status and why it ran. */
export const Attempts = ({ check }: Readonly<{ check: GateCheck }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  if (check.attempts.length === 0) {
    return (
      <Text size="xs" c="dimmed">
        {t("checks.noAttempt")}
      </Text>
    );
  }
  return (
    <Stack gap={2} component="ol" m={0} p={0} style={{ listStyle: "none" }} data-testid="check-attempts">
      {check.attempts.map((attempt, index) => (
        <Group key={`${String(attempt.at)}-${String(index)}`} component="li" gap="xs" wrap="nowrap">
          <Text size="xs" c="dimmed" style={{ fontVariantNumeric: "tabular-nums", flex: "none" }}>
            {t("checks.attempt", { number: index + 1 })} · {format.dateTime(isoOfEpoch(attempt.at))}
          </Text>
          <CheckBadge result={attempt.result} />
          <Text size="xs" c="dimmed" style={{ overflowWrap: "anywhere", minWidth: 0 }}>
            {[attempt.exit === null ? null : t("checks.exit", { code: attempt.exit }), attempt.reason === "" ? null : attempt.reason].filter((part) => part !== null).join(" · ")}
          </Text>
        </Group>
      ))}
    </Stack>
  );
};

/** One item's gate checks by category, each with its command, how it stands and every attempt in order. */
export const GateChecks = ({ checks }: Readonly<{ checks: readonly GateCheck[] }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  return (
    <Stack gap="sm" data-testid="gate-checks">
      {byCategory(checks, (check) => check.command).map(([category, own]) => (
        <Stack key={category} gap={6} data-category={category}>
          <Text size="xs" c="dimmed" tt="uppercase" fw={500}>
            {t(`checks.categories.${category}`)}
          </Text>
          {own.map((check) => (
            <Stack key={check.command} gap={4} data-testid="gate-check">
              <Group gap="xs" wrap="nowrap" justify="space-between">
                <Code dir="ltr" style={{ overflowWrap: "anywhere" }}>
                  {check.command}
                </Code>
                <CheckBadge result={check.result} />
              </Group>
              <Attempts check={check} />
            </Stack>
          ))}
        </Stack>
      ))}
    </Stack>
  );
};

interface GateRowProps {
  readonly command: string;
  readonly checks: readonly GateCheck[];
  readonly items: readonly ShiftItem[];
  readonly onOpenItem: ((item: ShiftItem) => void) | undefined;
}

/** One item's cell of a gate's row: the item, opening its receipt when it has one, how the gate stands for it, and its attempts. */
const GateItemRow = ({ item, check, onOpenItem }: Readonly<{ item: ShiftItem; check: GateCheck; onOpenItem: ((item: ShiftItem) => void) | undefined }>) => (
  <Table.Tr data-testid="gate-cell" data-item={item.id}>
    <Table.Td w="40%">
      {onOpenItem !== undefined && item.receiptId !== null ? (
        <Text component="button" type="button" size="sm" c="var(--mantine-primary-color-filled)" bg="transparent" bd={0} p={0} ta="start" style={{ cursor: "pointer" }} onClick={() => { onOpenItem(item); }}>
          {item.number}. <InlineText text={item.title} />
        </Text>
      ) : (
        <Text size="sm">
          {item.number}. <InlineText text={item.title} />
        </Text>
      )}
    </Table.Td>
    <Table.Td w={140}>
      <CheckBadge result={check.result} />
    </Table.Td>
    <Table.Td>
      <Attempts check={check} />
    </Table.Td>
  </Table.Tr>
);

/** One gate across the shift: its command, the whole shift's check of it, then each item it ran for. */
const GateRow = ({ command, checks, items, onOpenItem }: Readonly<GateRowProps>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const ofShift = checks.find((check) => check.itemId === null && check.command === command);
  return (
    <Stack gap={6} data-testid="gate-row" data-command={command}>
      <Code dir="ltr" style={{ alignSelf: "flex-start", overflowWrap: "anywhere" }}>
        {command}
      </Code>
      <Table.ScrollContainer minWidth={420}>
        <Table fz="sm" verticalSpacing={4}>
          <Table.Tbody>
            {ofShift !== undefined && (
              <Table.Tr data-testid="gate-cell">
                <Table.Td w="40%">{t("checks.wholeShift")}</Table.Td>
                <Table.Td w={140}>
                  <CheckBadge result={ofShift.result} />
                </Table.Td>
                <Table.Td>
                  <Attempts check={ofShift} />
                </Table.Td>
              </Table.Tr>
            )}
            {items.map((item) => {
              const check = checks.find((candidate) => candidate.command === command && candidate.itemId === item.id);
              return check === undefined ? null : <GateItemRow key={item.id} item={item} check={check} onOpenItem={onOpenItem} />;
            })}
          </Table.Tbody>
        </Table>
      </Table.ScrollContainer>
    </Stack>
  );
};

/** Each gate's history across the shift's items: one row a gate, one cell an item, with its attempts counted. */
export const GateHistory = ({ checks, items, onOpenItem }: Readonly<{ checks: readonly GateCheck[]; items: readonly ShiftItem[]; onOpenItem?: (item: ShiftItem) => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const commands = [...new Set(checks.map((check) => check.command))];
  if (commands.length === 0) {
    return (
      <Text size="sm" c="dimmed">
        {t("checks.none")}
      </Text>
    );
  }
  return (
    <Stack gap="md" data-testid="gate-history">
      {byCategory(commands, (command) => command).map(([category, own]) => (
        <Stack key={category} gap="xs" data-category={category}>
          <Text size="xs" c="dimmed" tt="uppercase" fw={500}>
            {t(`checks.categories.${category}`)}
          </Text>
          {own.map((command) => (
            <GateRow key={command} command={command} checks={checks} items={items} onOpenItem={onOpenItem} />
          ))}
        </Stack>
      ))}
    </Stack>
  );
};
