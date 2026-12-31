import type { DeliveredItem, DeliverySummary } from "@contracts/history";
import { classNames } from "@core/class-names";
import { NAMESPACES } from "@core/constants";
import { Accordion, Anchor, Badge, Group, Paper, Stack, Text } from "@mantine/core";
import { Blocks } from "@shared/markdown/Blocks";
import { InlineText } from "@shared/markdown/InlineText";
import { parseBlocks } from "@shared/markdown/parse";
import { projectShiftPath } from "@shared/project-tabs";
import { recordLinks } from "@shared/records/paths";
import { Fact } from "@shared/records/RecordPart";
import surfaces from "@shared/ui/surfaces.module.css";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

/** What an item's summary says, in the order a person reads it; the first two are always shown, also when they are missing. */
const FIELDS = ["outcome", "verification", "limitations", "decisions", "references"] as const satisfies readonly (keyof DeliveredItem)[];
const ALWAYS = new Set<string>(["outcome", "verification"]);

const ItemFields = ({ projectId, path, item }: Readonly<{ projectId: string; path: string; item: DeliveredItem }>) => {
  const { t } = useTranslation(NAMESPACES.history);
  return (
    <Stack gap="sm">
      {FIELDS.filter((field) => item[field] !== null || ALWAYS.has(field)).map((field) => {
        const text = item[field];
        return (
          <Fact key={field} label={t(`delivery.fields.${field}`)}>
            {text === null ? <Text size="sm" c="orange">{t("delivery.missingField")}</Text> : <Blocks blocks={parseBlocks(text)} context={recordLinks(projectId, path)} />}
          </Fact>
        );
      })}
    </Stack>
  );
};

const titleOf = ({ number, title }: DeliveredItem): string => (number === null ? title : `${String(number)}. ${title}`);

/** One condensed shift's delivery summary: every completed item opens to its outcome, how it was checked and what was decided. */
export const DeliverySummaryView = ({ projectId, summary }: Readonly<{ projectId: string; summary: DeliverySummary }>) => {
  const { t } = useTranslation(NAMESPACES.history);
  const { covered, completed, missing } = summary;
  const whole = covered === completed;
  return (
    <Paper p="md" radius="lg" className={classNames(surfaces.solid, surfaces.onPage)} component="article" data-testid="delivery-summary" data-folder={summary.folder}>
      <Stack gap="sm">
        <Group justify="space-between" wrap="wrap" gap="xs">
          <Text component="h3" fw={600} m={0}>
            <InlineText text={summary.title === "" ? summary.folder : summary.title} />
          </Text>
          <Badge variant="light" color={whole ? "teal" : "orange"} tt="none" data-testid="coverage">
            {t("delivery.coverage", { covered, completed })}
          </Badge>
        </Group>
        {missing.length > 0 && (
          <Stack gap={2} data-testid="not-covered">
            <Text size="sm" fw={500}>
              {t("delivery.notCovered")}
            </Text>
            {missing.map((title) => (
              <Text key={title} size="sm" c="dimmed">
                <InlineText text={title} />
              </Text>
            ))}
          </Stack>
        )}
        {summary.items.length > 0 && (
          <Accordion multiple>
            {summary.items.map((item) => (
              <Accordion.Item key={item.id ?? titleOf(item)} value={item.id ?? titleOf(item)}>
                <Accordion.Control>
                  <Text size="sm">
                    <InlineText text={titleOf(item)} />
                  </Text>
                </Accordion.Control>
                <Accordion.Panel>
                  <ItemFields projectId={projectId} path={summary.path} item={item} />
                </Accordion.Panel>
              </Accordion.Item>
            ))}
          </Accordion>
        )}
        <Group gap="md">
          {summary.usage !== null && (
            <Text size="xs" c="dimmed">
              {summary.usage}
            </Text>
          )}
          {summary.records === null ? (
            <Text size="xs" c="dimmed">
              {t("delivery.recordsGone")}
            </Text>
          ) : (
            <Anchor component={Link} to={projectShiftPath(projectId, summary.records)} size="xs">
              {t("delivery.openRecords")}
            </Anchor>
          )}
        </Group>
      </Stack>
    </Paper>
  );
};

/** What each condensed shift delivered: every completed item opens to its outcome, how it was checked and what was decided, also once the shift's records are gone. */
export const DeliverySummaries = ({ projectId, summaries }: Readonly<{ projectId: string; summaries: readonly DeliverySummary[] }>) => (
  <Stack gap="md">
    {summaries.map((summary) => (
      <DeliverySummaryView key={summary.folder} projectId={projectId} summary={summary} />
    ))}
  </Stack>
);
