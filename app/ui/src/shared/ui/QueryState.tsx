import { Alert, Button, Loader, Stack, Text } from "@mantine/core";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { ApiError } from "../api/client";

interface Props {
  readonly isPending: boolean;
  readonly error: Error | null;
  readonly onRetry: () => void;
  readonly children: ReactNode;
}

/** Loading, failed with a retry, or the content: one place decides which a screen shows. */
export const QueryState = ({ isPending, error, onRetry, children }: Readonly<Props>) => {
  const { t } = useTranslation();
  if (isPending) {
    return (
      <Stack align="center" p="xl">
        <Loader aria-label={t("states.loading")} />
      </Stack>
    );
  }
  if (error) {
    const code = error instanceof ApiError ? error.code : "internal";
    return (
      <Alert color="red" variant="light">
        <Stack gap="sm" align="flex-start">
          <Text size="sm">{t(`errors.${code}`)}</Text>
          <Button size="xs" variant="light" onClick={onRetry}>
            {t("actions.retry")}
          </Button>
        </Stack>
      </Alert>
    );
  }
  return <>{children}</>;
};
