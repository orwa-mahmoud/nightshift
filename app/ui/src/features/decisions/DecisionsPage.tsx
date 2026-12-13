import { NAMESPACES } from "@core/constants";
import { Stack } from "@mantine/core";
import { PageHeading } from "@shared/ui/PageActions";
import { useTranslation } from "react-i18next";
import { DecisionsList } from "./DecisionsList";

/** Every decision across every ready project, in one list. */
export const DecisionsPage = () => {
  const { t } = useTranslation(NAMESPACES.decisions);
  return (
    <Stack gap="lg">
      <PageHeading name={t("table")} />
      <DecisionsList tableId="decisions-all" showProject />
    </Stack>
  );
};
