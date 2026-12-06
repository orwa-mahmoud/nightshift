import type { BackgroundChoice, DockSide, DockVisibility, ThemeMode } from "@contracts/settings";
import { BACKGROUND_CHOICES, BACKGROUND_IMAGE_TYPES, DOCK_SIDES, DOCK_VISIBILITY, THEME_MODES } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { LANGUAGES } from "@core/languages";
import { Button, Card, FileButton, Group, Radio, SegmentedControl, Select, Stack, Text, Title } from "@mantine/core";
import { ApiError } from "@shared/api/client";
import { useRemoveBackground, useSetBackground, useSettings, useUpdateSettings } from "@shared/settings/use-settings";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import surfaces from "@shared/ui/surfaces.module.css";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";

const BROWSER = "browser";

const Section = ({ title, children }: Readonly<{ title: string; children: ReactNode }>) => (
  <Card padding="md" className={surfaces.glass}>
    <Stack gap="sm">
      <Title order={2} size="h4">
        {title}
      </Title>
      {children}
    </Stack>
  </Card>
);

const MutationError = ({ error }: Readonly<{ error: Error | null }>) => {
  const { t } = useTranslation();
  if (error === null) return null;
  return <StateView state={{ kind: "failed", message: t(`errors.${error instanceof ApiError ? error.code : "internal"}`) }} />;
};

/** Each part saves itself the moment it changes; there is no page-wide save. */
export const SettingsPage = () => {
  const { t } = useTranslation(NAMESPACES.settings);
  const { t: tCommon } = useTranslation();
  const settings = useSettings();
  const update = useUpdateSettings();
  const setBackground = useSetBackground();
  const removeBackground = useRemoveBackground();
  const current = settings.data?.settings;

  return (
    <QueryState isPending={settings.isPending} error={settings.error} onRetry={() => void settings.refetch()}>
      {current && settings.data && (
        <Stack gap="md" maw={720}>
          <Section title={t("theme.label")}>
            <SegmentedControl
              value={current.theme}
              onChange={(value) => update.mutate({ theme: value as ThemeMode })}
              data={Object.values(THEME_MODES).map((value) => ({ value, label: t(`theme.${value}`) }))}
            />
          </Section>

          <Section title={t("language.label")}>
            <Select
              value={current.language ?? BROWSER}
              onChange={(value) => update.mutate({ language: value === null || value === BROWSER ? null : value })}
              allowDeselect={false}
              data={[
                { value: BROWSER, label: t("language.browser") },
                ...LANGUAGES.map((language) => ({ value: language.code, label: language.name })),
              ]}
            />
          </Section>

          <Section title={t("background.label")}>
            <Text size="sm" c="dimmed">
              {t("background.hint")}
            </Text>
            <Radio.Group value={current.background} onChange={(value) => update.mutate({ background: value as BackgroundChoice })}>
              <Stack gap="xs">
                <Radio value={BACKGROUND_CHOICES.shipped} label={t("background.shipped")} />
                <Radio value={BACKGROUND_CHOICES.own} label={t("background.own")} disabled={!settings.data.hasOwnBackground} />
                <Radio value={BACKGROUND_CHOICES.none} label={t("background.none")} />
              </Stack>
            </Radio.Group>
            <Group gap="sm">
              <FileButton onChange={(file) => file && setBackground.mutate(file)} accept={BACKGROUND_IMAGE_TYPES.join(",")}>
                {(props) => (
                  <Button {...props} variant="light" size="xs" loading={setBackground.isPending}>
                    {t("background.upload")}
                  </Button>
                )}
              </FileButton>
              {settings.data.hasOwnBackground && (
                <Button variant="subtle" color="red" size="xs" loading={removeBackground.isPending} onClick={() => removeBackground.mutate()}>
                  {t("background.remove")}
                </Button>
              )}
            </Group>
            <MutationError error={setBackground.error ?? removeBackground.error} />
          </Section>

          <Section title={t("dock.label")}>
            <Group gap="lg" align="flex-start" wrap="wrap">
              <Stack gap={4}>
                <Text size="sm">{t("dock.side")}</Text>
                <SegmentedControl
                  value={current.dock.side}
                  onChange={(value) => update.mutate({ dock: { side: value as DockSide } })}
                  data={Object.values(DOCK_SIDES).map((value) => ({ value, label: tCommon(`dock.sides.${value}`) }))}
                />
              </Stack>
              <Stack gap={4}>
                <Text size="sm">{t("dock.visibility")}</Text>
                <SegmentedControl
                  value={current.dock.visibility}
                  onChange={(value) => update.mutate({ dock: { visibility: value as DockVisibility } })}
                  data={Object.values(DOCK_VISIBILITY).map((value) => ({ value, label: t(`dock.${value}`) }))}
                />
              </Stack>
            </Group>
          </Section>

          <MutationError error={update.error} />
        </Stack>
      )}
    </QueryState>
  );
};
