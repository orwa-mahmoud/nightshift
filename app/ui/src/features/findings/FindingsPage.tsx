import { NAMESPACES } from "@core/constants";
import { Stack } from "@mantine/core";
import { PageHeading } from "@shared/ui/PageActions";
import { useTranslation } from "react-i18next";
import { FindingsPanel } from "./FindingsPanel";

/** Every open finding across every ready project, in one list. */
export const FindingsPage = () => {
  const { t } = useTranslation(NAMESPACES.findings);
  return (
    <Stack gap="lg">
      <PageHeading name={t("table")} />
      <FindingsPanel />
    </Stack>
  );
};
