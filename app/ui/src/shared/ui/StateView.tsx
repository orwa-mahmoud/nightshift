import { Alert, Button, Skeleton, Stack, Text } from "@mantine/core";
import { IconLock, IconMoodEmpty } from "@tabler/icons-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";

export type ViewState =
  | { readonly kind: "loading"; readonly skeleton?: ReactNode }
  | { readonly kind: "empty"; readonly message?: string; readonly action?: { readonly label: string; readonly onClick: () => void } }
  | { readonly kind: "no-access" }
  | { readonly kind: "failed"; readonly message: string; readonly onRetry?: () => void };

const DEFAULT_SKELETON_ROWS = 3;

/** The one shared look for loading, empty, no access and failed, used by every screen. */
export const StateView = ({ state }: Readonly<{ state: ViewState }>) => {
  const { t } = useTranslation();
  switch (state.kind) {
    case "loading":
      return (
        state.skeleton ?? (
          <Stack gap="sm" aria-busy="true" aria-label={t("states.loading")}>
            {Array.from({ length: DEFAULT_SKELETON_ROWS }, (_, i) => (
              <Skeleton key={i} height={56} radius="md" />
            ))}
          </Stack>
        )
      );
    case "empty":
      return (
        <Stack align="center" gap="xs" py="xl" c="dimmed">
          <IconMoodEmpty size={28} stroke={1.5} />
          <Text size="sm">{state.message ?? t("states.empty")}</Text>
          {state.action !== undefined && (
            <Button size="xs" variant="light" mt={4} onClick={state.action.onClick}>
              {state.action.label}
            </Button>
          )}
        </Stack>
      );
    case "no-access":
      return (
        <Stack align="center" gap="xs" py="xl" c="dimmed">
          <IconLock size={28} stroke={1.5} />
          <Text size="sm">{t("states.noAccess")}</Text>
        </Stack>
      );
    case "failed":
      return (
        <Alert color="red" variant="light" role="alert">
          <Stack gap="sm" align="flex-start">
            <Text size="sm">{state.message}</Text>
            {state.onRetry && (
              <Button size="xs" variant="light" onClick={state.onRetry}>
                {t("actions.retry")}
              </Button>
            )}
          </Stack>
        </Alert>
      );
  }
};
