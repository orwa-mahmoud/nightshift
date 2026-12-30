import { ERROR_CODES } from "@contracts/api";
import type { CatalogEntry } from "@contracts/catalogs";
import { NAMESPACES } from "@core/constants";
import { Anchor, Group, Stack, Text } from "@mantine/core";
import { ApiError } from "@shared/api/client";
import { useCatalogs } from "@shared/catalogs/api";
import { CATALOG_KIND_PARAM } from "@shared/catalogs/kind-param";
import { CATALOG_NAMES } from "@shared/catalogs/words";
import { useViewParam } from "@shared/hooks/use-view-param";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { ViewSwitch } from "@shared/ui/ViewSwitch";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { CatalogBrowser } from "./CatalogBrowser";
import classes from "./catalogs.module.css";
import { KindRail } from "./KindRail";
import { CATALOGS_PAGE_PATHS } from "./paths";
import { isProjects } from "./tree";

/** The part of the address that says how much of the catalogs shows. */
const SHOWS_PARAM = "shows";
const SHOWS = ["own", "everything"] as const;
type Shows = (typeof SHOWS)[number];

const COUNTED: Readonly<Record<Shows, (entry: CatalogEntry) => boolean>> = { own: isProjects, everything: (entry) => entry.hiddenFor.length === 0 };

/**
 * What one project keeps of the catalogs for itself, and, on asking, everything it reads: an entry
 * is made its own here, and given back here. The one set every project reads has its own page.
 */
export const ProjectCatalogs = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const catalogs = useCatalogs(projectId);
  const all = catalogs.data?.catalogs ?? [];
  const [shows, setShows] = useViewParam<Shows>(SHOWS_PARAM, SHOWS);
  const [name, show] = useViewParam<string>(CATALOG_KIND_PARAM, all.length === 0 ? CATALOG_NAMES : all.map((catalog) => catalog.name));
  const pluginMissing = catalogs.error instanceof ApiError && catalogs.error.code === ERROR_CODES.pluginMissing;
  return (
    <Stack gap="lg" data-testid="project-catalogs">
      <Section>
        <Group justify="space-between" gap="md" wrap="wrap">
          <Text size="sm" c="dimmed" flex="1 1 320px">
            {t("ofProject.says")}{" "}
            <Anchor component={Link} to={CATALOGS_PAGE_PATHS.all} size="sm">
              {t("ofProject.common")}
            </Anchor>
          </Text>
          <ViewSwitch label={t("ofProject.label")} value={shows} onChange={setShows} options={SHOWS.map((value) => ({ value, label: t(`ofProject.${value}`) }))} />
        </Group>
      </Section>
      <QueryState isPending={catalogs.isPending} error={catalogs.error} hasData={catalogs.data !== undefined} onRetry={() => void catalogs.refetch()} {...(pluginMissing ? { failureMessage: t("pluginMissing") } : {})}>
        <div className={classes.layout}>
          <KindRail catalogs={all} name={name} onName={show} counts={COUNTED[shows]} />
          <CatalogBrowser place={projectId} catalogs={all} name={name} onName={show} ownOnly={shows === "own"} onEverything={() => { setShows("everything"); }} />
        </div>
      </QueryState>
    </Stack>
  );
};
