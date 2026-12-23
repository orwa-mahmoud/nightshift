import { Container } from "@mantine/core";
import { PROJECTS_LIST_PATH } from "@shared/project-tabs";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";

/** An address no page answers, or a page whose project is gone: said in place, with the way back and the dock still around it. */
export const NotFound = ({ message }: Readonly<{ message?: string }>) => {
  const { t } = useTranslation();
  const navigate = useNavigate();
  return (
    <Container size="lg" py="lg" data-testid="not-found">
      <StateView state={{ kind: "empty", message: message ?? t("errors.not-found"), action: { label: t("errors.backHome"), onClick: () => void navigate(PROJECTS_LIST_PATH) } }} />
    </Container>
  );
};
