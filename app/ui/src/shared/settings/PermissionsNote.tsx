import type { ShiftPermission } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Stack, Text } from "@mantine/core";
import { useFactWords } from "@shared/catalogs/words";
import { useFormat } from "@shared/format";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";
import { type PermissionsAsked, type SettingsPlace, usePermissions } from "./rules";

interface Told {
  readonly allowed: boolean;
  readonly by: ShiftPermission["by"];
  readonly profile: string | null;
  readonly categories: readonly string[];
}

/** The permissions as sentences need them: those with one answer from one sayer together, the denied first. */
const grouped = (permissions: readonly ShiftPermission[]): readonly Told[] => {
  const groups = new Map<string, Told>();
  for (const { allowed, by, profile, category } of permissions) {
    const key = [allowed, by, profile].join("|");
    groups.set(key, { allowed, by, profile, categories: [...(groups.get(key)?.categories ?? []), category] });
  }
  return [...groups.values()].sort((one, other) => Number(one.allowed) - Number(other.allowed));
};

/** The profile in use and what the shift may do with it, each with who says so. It is there to be read: nothing waits for it. */
export const PermissionsNote = ({ projectId, place, asked }: Readonly<{ projectId: string; place: SettingsPlace; asked?: PermissionsAsked }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const words = useFactWords();
  const format = useFormat();
  const { data, error, refetch } = usePermissions(projectId, place, asked);
  if (error !== null) return <StateView state={{ kind: "failed", message: t("permissions.unread"), onRetry: () => void refetch() }} />;
  if (data === undefined) return null;
  return (
    <Stack gap={2} data-testid="permissions-note">
      <Text size="sm" fw={600}>
        {t("permissions.title")}
      </Text>
      <Text size="sm" c="dimmed">
        {t("permissions.profile", { profile: data.profile })}
      </Text>
      {grouped(data.permissions).map(({ allowed, by, profile, categories }) => (
        <Text key={[allowed, by, profile].join("|")} size="sm">
          {t(`permissions.${allowed ? "allowed" : "denied"}.${by}`, { names: format.names(categories.map((category) => words.name(category))), profile })}
        </Text>
      ))}
    </Stack>
  );
};
