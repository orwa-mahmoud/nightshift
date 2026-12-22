import { Anchor, Group, Text } from "@mantine/core";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

/** Said above figures that are no longer added to, with the way to the setting that records them. */
export const RecordingOff = ({ words, to }: Readonly<{ words: string; to: string }>) => {
  const { t } = useTranslation();
  return (
    <Group gap="sm">
      <Text size="sm">{words}</Text>
      <Anchor component={Link} to={to} size="sm">
        {t("computer.openSetting")}
      </Anchor>
    </Group>
  );
};
