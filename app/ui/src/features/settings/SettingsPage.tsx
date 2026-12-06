import { BACKGROUND_CHOICES, BACKGROUND_IMAGE_TYPES, DOCK_SIDES, DOCK_VISIBILITY, FOLLOW_BROWSER_LANGUAGE, THEME_MODES } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { LANGUAGES } from "@core/languages";
import { Button, Card, FileButton, Group, Radio, SegmentedControl, Select, Stack, Text, Title } from "@mantine/core";
import { ApiError } from "@shared/api/client";
import { reportError } from "@shared/api/report-error";
import { clickCall, useCatalog } from "@shared/catalog/context";
import { useReceiptProblem } from "@shared/catalog/receipt-problem";
import { useRemoveBackground, useSetBackground, useSettings } from "@shared/settings/use-settings";
import { useState } from "react";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import surfaces from "@shared/ui/surfaces.module.css";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";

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
  const catalog = useCatalog();
  const problemOf = useReceiptProblem();
  const [callProblem, setCallProblem] = useState<string | null>(null);
  /** Each control calls the same catalog action an agent would. */
  const call = (key: string, args: Record<string, unknown>): void => {
    setCallProblem(null);
    catalog.execute(clickCall(key, args)).then(
      (receipt) => {
        if (receipt.status === "failed" || receipt.status === "rejected") setCallProblem(problemOf(receipt));
      },
      (error: unknown) => {
        reportError(error, key);
        setCallProblem(tCommon("errors.internal"));
      },
    );
  };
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
              onChange={(value) => { call("theme.set", { theme: value }); }}
              data={Object.values(THEME_MODES).map((value) => ({ value, label: t(`theme.${value}`) }))}
            />
          </Section>

          <Section title={t("language.label")}>
            <Select
              value={current.language ?? FOLLOW_BROWSER_LANGUAGE}
              onChange={(value) => { call("language.set", { language: value ?? FOLLOW_BROWSER_LANGUAGE }); }}
              allowDeselect={false}
              data={[
                { value: FOLLOW_BROWSER_LANGUAGE, label: t("language.browser") },
                ...LANGUAGES.map((language) => ({ value: language.code, label: language.name })),
              ]}
            />
          </Section>

          <Section title={t("background.label")}>
            <Text size="sm" c="dimmed">
              {t("background.hint")}
            </Text>
            <Radio.Group value={current.background} onChange={(value) => { call("background.set", { background: value }); }}>
              <Stack gap="xs">
                <Radio value={BACKGROUND_CHOICES.shipped} label={t("background.shipped")} />
                <Radio value={BACKGROUND_CHOICES.own} label={t("background.own")} disabled={!settings.data.hasOwnBackground} />
                <Radio value={BACKGROUND_CHOICES.none} label={t("background.none")} />
              </Stack>
            </Radio.Group>
            <Group gap="sm">
              <FileButton onChange={(file) => { if (file !== null) setBackground.mutate(file); }} accept={BACKGROUND_IMAGE_TYPES.join(",")}>
                {(props) => (
                  <Button {...props} variant="light" size="xs" loading={setBackground.isPending}>
                    {t("background.upload")}
                  </Button>
                )}
              </FileButton>
              {settings.data.hasOwnBackground && (
                <Button variant="subtle" color="red" size="xs" loading={removeBackground.isPending} onClick={() => { removeBackground.mutate(); }}>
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
                  onChange={(value) => { call("dock.move", { side: value }); }}
                  data={Object.values(DOCK_SIDES).map((value) => ({ value, label: tCommon(`dock.sides.${value}`) }))}
                />
              </Stack>
              <Stack gap={4}>
                <Text size="sm">{t("dock.visibility")}</Text>
                <SegmentedControl
                  value={current.dock.visibility}
                  onChange={(value) => { call("dock.visibility", { visibility: value }); }}
                  data={Object.values(DOCK_VISIBILITY).map((value) => ({ value, label: t(`dock.${value}`) }))}
                />
              </Stack>
            </Group>
          </Section>

          {callProblem !== null && <StateView state={{ kind: "failed", message: callProblem }} />}
        </Stack>
      )}
    </QueryState>
  );
};
