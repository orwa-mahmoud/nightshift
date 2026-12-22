import { NAMESPACES } from "@core/constants";
import { leftToRight } from "@core/direction";
import { Text } from "@mantine/core";
import { useTranslation } from "react-i18next";

/** Under a field: the whole path that what was typed in it stands for. */
export const WholePath = ({ path }: Readonly<{ path: string }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  return (
    <Text size="xs" c="dimmed" role="status" style={{ overflowWrap: "anywhere" }} data-testid="folder-place">
      {t("records.place", { folder: leftToRight(path) })}
    </Text>
  );
};
