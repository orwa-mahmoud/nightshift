import { NAMESPACES } from "@core/constants";
import { Text } from "@mantine/core";
import { useTranslation } from "react-i18next";

/** The line that says a change was saved, shown once it was. */
export const Saved = ({ shown }: Readonly<{ shown: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  return shown ? (
    <Text size="xs" c="teal" role="status">
      {t("saved")}
    </Text>
  ) : null;
};
