import { Container } from "@mantine/core";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";

/** An address no page answers: said in place, with the dock still around it. */
export const NotFound = () => {
  const { t } = useTranslation();
  return (
    <Container size="lg" py="lg" data-testid="not-found">
      <StateView state={{ kind: "empty", message: t("errors.not-found") }} />
    </Container>
  );
};
