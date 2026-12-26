import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { Alert, Button, List, Stack, Text } from "@mantine/core";
import { useAction } from "@shared/catalog/context";
import { useClick } from "@shared/catalog/use-click";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { IconFileDownload } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { saveSupportFile } from "./api";
import { WrappedPath } from "@shared/ui/listed";

const SAVE_KEY = "health.support-file";
const HOLDS = ["versions", "state", "settings"] as const;

/** Saves a file that says how Nightshift stands in the project, for whoever helps with a problem: what it holds is said first, and it is sent nowhere. */
export const SupportFile = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const { call, busy, error } = useClick();
  const [saved, setSaved] = useState<string | null>(null);
  useAction(
    () => ({
      descriptor: {
        key: SAVE_KEY,
        kind: ACTION_KINDS.write,
        description: "Save a support file in the project: versions, runtime state, settings in force and counts, with no code, prompts, messages or keys. It stays on the computer and is sent nowhere.",
        on: { projectId },
        arguments: { type: "object", properties: {}, required: [], additionalProperties: false },
      },
      run: async () => {
        const { path } = await saveSupportFile(projectId);
        setSaved(path);
        return { path };
      },
    }),
    [projectId],
  );
  return (
    <Section title={t("support.title")}>
      <Stack gap="sm" align="flex-start" data-testid="support-file">
        <Text size="sm">{t("support.about")}</Text>
        <List size="sm">{HOLDS.map((part) => <List.Item key={part}>{t(`support.holds.${part}`)}</List.Item>)}</List>
        <Text size="sm">{t("support.never")}</Text>
        <Button size="xs" variant="default" leftSection={<IconFileDownload size={14} />} loading={busy !== null} onClick={() => { call(SAVE_KEY, {}); }}>
          {t("support.save")}
        </Button>
        {error !== null && <StateView state={{ kind: "failed", message: error }} />}
        {saved !== null && (
          <Alert color="teal" variant="light" role="status">
            <Text size="sm">{t("support.saved")}</Text>
            <WrappedPath path={saved} />
          </Alert>
        )}
      </Stack>
    </Section>
  );
};
