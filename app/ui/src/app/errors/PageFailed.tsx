import { Container } from "@mantine/core";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";

/** A page that broke: the message in its place, with a retry; the dock stays usable around it. */
export const PageFailed = ({ onRetry }: Readonly<{ onRetry?: () => void }>) => {
  const { t } = useTranslation();
  return (
    <Container size="lg" py="lg">
      <StateView state={onRetry ? { kind: "failed", message: t("errors.page"), onRetry } : { kind: "failed", message: t("errors.page") }} />
    </Container>
  );
};
