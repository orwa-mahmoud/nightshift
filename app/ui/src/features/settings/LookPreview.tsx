import { classNames } from "@core/class-names";
import { NAMESPACES } from "@core/constants";
import { Badge, Button, Group, Paper, Progress, Stack, Text, TextInput, Title } from "@mantine/core";
import surfaces from "@shared/ui/surfaces.module.css";
import { IconPlayerPlay, IconSearch } from "@tabler/icons-react";
import type { Ref } from "react";
import { useTranslation } from "react-i18next";
import classes from "./settings.module.css";

/** How far along the sample run's bar is. */
const SAMPLE_PROGRESS = 72;

/**
 * A small piece of the app drawn with the person's look as it stands: a heading, reading text and
 * small print, a field, a button in the main colour, a badge in the second and a bar in both.
 */
export const LookPreview = ({ bodyRef }: Readonly<{ bodyRef: Ref<HTMLParagraphElement> }>) => {
  const { t } = useTranslation(NAMESPACES.settings);
  return (
    <Paper className={classNames(classes.preview, surfaces.glass)} component="section" aria-label={t("preview.label")}>
      <Text className={classes.previewLabel}>{t("preview.label")}</Text>
      <Stack gap="sm">
        <Group justify="space-between" align="flex-start" gap="sm">
          <Title order={3}>{t("preview.heading")}</Title>
          <Badge color="secondary" variant="light">
            {t("preview.badge")}
          </Badge>
        </Group>
        <Text ref={bodyRef}>{t("preview.body")}</Text>
        <Progress.Root size="md">
          <Progress.Section value={SAMPLE_PROGRESS} className={classes.previewBar} />
        </Progress.Root>
        <Text size="xs" c="dimmed">
          {t("preview.caption")}
        </Text>
        <TextInput leftSection={<IconSearch size={16} />} placeholder={t("preview.field")} aria-label={t("preview.field")} readOnly />
        <Group justify="flex-end">
          <Button leftSection={<IconPlayerPlay size={16} />} tabIndex={-1}>
            {t("preview.action")}
          </Button>
        </Group>
      </Stack>
      <Text size="xs" c="dimmed" mt="md">
        {t("preview.note")}
      </Text>
    </Paper>
  );
};
