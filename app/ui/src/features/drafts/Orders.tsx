import type { WorkOrder } from "@contracts/drafts";
import { NAMESPACES } from "@core/constants";
import { Accordion, Anchor, Badge, Group, Stack, Text, Title } from "@mantine/core";
import { InlineText } from "@shared/markdown/InlineText";
import { Blocks } from "@shared/markdown/Blocks";
import { parseBlocks } from "@shared/markdown/parse";
import { recordFileUrl } from "@shared/records/paths";
import { IconClockHour4 } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";

/** The timed orders Hunt left for later: how long each runs, what it says, and what starts them. */
export const Orders = ({ projectId, orders, path }: Readonly<{ projectId: string; orders: readonly WorkOrder[]; path: string }>) => {
  const { t } = useTranslation(NAMESPACES.drafts);
  const { t: tCommon } = useTranslation();
  if (orders.length === 0) return null;
  return (
    <Stack gap="xs" component="section" aria-label={t("orders.title")} data-testid="work-orders">
      <Group justify="space-between">
        <Title order={2} size="h4">
          {t("orders.title")}
        </Title>
        <Anchor href={recordFileUrl(projectId, path)} target="_blank" rel="noreferrer" size="sm">
          {tCommon("record.openFile")}
        </Anchor>
      </Group>
      <Text size="sm" c="dimmed">
        {t("orders.starts")}
      </Text>
      <Accordion variant="separated" radius="md">
        {orders.map((order, index) => (
          <Accordion.Item key={`${order.created}-${String(index)}`} value={`${order.created}-${String(index)}`}>
            <Accordion.Control icon={<IconClockHour4 size={18} />}>
              <Group justify="space-between" wrap="nowrap" pe="sm">
                <Text size="sm" fw={600}>
                  <InlineText text={order.title} />
                </Text>
                <Badge variant="light" style={{ flex: "none" }}>
                  {order.hours === "" ? t("orders.finite") : t("orders.hours", { hours: order.hours, count: Number.parseFloat(order.hours) })}
                </Badge>
              </Group>
            </Accordion.Control>
            <Accordion.Panel>
              <Blocks blocks={parseBlocks(order.body)} />
            </Accordion.Panel>
          </Accordion.Item>
        ))}
      </Accordion>
    </Stack>
  );
};
