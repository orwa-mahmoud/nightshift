import { CATALOG_SCOPES, CATALOG_SOURCES } from "@contracts/catalogs";
import { NAMESPACES } from "@core/constants";
import { Badge, Button, Group, Paper, Stack, Text } from "@mantine/core";
import { IconBooks } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { useCatalogs } from "./api";
import { catalogsPath } from "./paths";
import { isCatalogName } from "./words";

/**
 * The choices a project makes in the catalogs: the team's own entries it keeps and the entries it
 * hides, per kind, with the way into the catalogs page for this project. Nothing shows while the
 * catalogs cannot be read; the page itself says why.
 */
export const ProjectCatalogsSummary = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const catalogs = useCatalogs(projectId);
  const all = catalogs.data?.catalogs ?? [];
  const own = all
    .map((catalog) => ({
      name: catalog.name,
      team: catalog.entries.filter((entry) => entry.source === CATALOG_SOURCES.team).length,
      hidden: catalog.entries.filter((entry) => entry.hiddenFor.includes(CATALOG_SCOPES.team)).length,
    }))
    .filter((kind) => kind.team > 0 || kind.hidden > 0);
  if (catalogs.data === undefined) return null;
  return (
    <Paper withBorder radius="lg" p="md" data-testid="project-catalogs">
      <Group justify="space-between" wrap="wrap" gap="sm">
        <Stack gap={4} style={{ flex: 1, minWidth: 240 }}>
          <Group gap={6}>
            <IconBooks size={16} color="var(--mantine-primary-color-filled)" />
            <Text fw={600} size="sm">
              {t("project.title")}
            </Text>
          </Group>
          {own.length === 0 ? (
            <Text size="sm" c="dimmed">
              {t("project.none")}
            </Text>
          ) : (
            <Group gap={6} wrap="wrap">
              {own.map((kind) => (
                <Badge key={kind.name} variant="light" color="gray" tt="none" size="md" data-testid="project-catalog-kind" data-catalog={kind.name}>
                  {isCatalogName(kind.name) ? t(`names.${kind.name}`) : kind.name}: {t("project.own", { count: kind.team })}
                  {kind.hidden > 0 && ` · ${t("project.hidden", { count: kind.hidden })}`}
                </Badge>
              ))}
            </Group>
          )}
        </Stack>
        <Button component={Link} to={catalogsPath(projectId)} variant="light" size="sm">
          {t("project.open")}
        </Button>
      </Group>
    </Paper>
  );
};
