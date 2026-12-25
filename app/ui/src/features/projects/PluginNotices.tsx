import { PLUGIN_INSTALL_URL } from "@contracts/plugin";
import { NAMESPACES } from "@core/constants";
import { Alert, Anchor, Group, Text } from "@mantine/core";
import { useReason } from "@shared/api/reason";
import { useTranslation } from "react-i18next";
import { usePlugin } from "./api";

/** On the page itself, because nothing works without it: the plugin is not installed, or the copy there cannot run. */
export const PluginMissing = () => {
  const { t } = useTranslation(NAMESPACES.projects);
  const reason = useReason();
  const plugin = usePlugin();
  if (plugin.data === undefined || plugin.data.installed) return null;
  const { detail, words } = plugin.data;
  return (
    <Alert color="yellow" variant="light">
      <Group gap="xs">
        <Text size="sm" style={{ overflowWrap: "anywhere" }}>{detail == null ? t("plugin.missing") : reason(detail, words ?? undefined)}</Text>
        <Anchor href={PLUGIN_INSTALL_URL} target="_blank" rel="noreferrer" size="sm">
          {t("plugin.install")}
        </Anchor>
      </Group>
    </Alert>
  );
};

/** The plugin version the app found, beside where the list is read from. */
export const PluginVersion = () => {
  const { t } = useTranslation(NAMESPACES.projects);
  const plugin = usePlugin();
  if (!plugin.data?.installed) return null;
  return (
    <Text size="xs">
      {plugin.data.version === null ? t("plugin.installedNoVersion") : t("plugin.installed", { version: plugin.data.version })}
    </Text>
  );
};
