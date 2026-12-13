import { ERROR_CODES } from "@contracts/api";
import type { Catalog } from "@contracts/catalogs";
import { PROJECT_STATES } from "@contracts/projects";
import { NAMESPACES } from "@core/constants";
import { Badge, Group, Select, Stack, Text, ThemeIcon, UnstyledButton } from "@mantine/core";
import { ApiError } from "@shared/api/client";
import { useViewParam } from "@shared/hooks/use-view-param";
import { useProjects } from "@shared/projects/use-projects";
import { PageHeading } from "@shared/ui/PageActions";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";
import { useSearchParams } from "react-router";
import { useCatalogs } from "./api";
import { CatalogBrowser } from "./CatalogBrowser";
import classes from "./catalogs.module.css";
import { kindColour, kindIcon } from "./kinds";
import { CATALOG_PROJECT_PARAM } from "./paths";
import { CATALOG_NAMES, isCatalogName } from "./words";

/** How many entries of a catalog show without the hidden ones. */
const shownCount = (catalog: Catalog): number => catalog.entries.filter((entry) => entry.hiddenFor.length === 0).length;

/** The kinds of catalog, each a press that shows it, with how many entries it holds and what it is for. */
const KindRail = ({ catalogs, name, onName }: Readonly<{ catalogs: readonly Catalog[]; name: string; onName: (name: string) => void }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  return (
    <nav className={classes.rail} aria-label={t("page.kinds")} data-testid="catalog-kinds">
      {catalogs.map((catalog) => {
        const KindIcon = kindIcon(catalog.name);
        const known = isCatalogName(catalog.name);
        return (
          <UnstyledButton key={catalog.name} className={classes.kind} data-active={catalog.name === name} aria-current={catalog.name === name ? "page" : undefined} onClick={() => { onName(catalog.name); }} data-testid="catalog-kind" data-catalog={catalog.name}>
            <ThemeIcon size={30} radius="md" variant="light" color={kindColour(catalog.name)} aria-hidden>
              <KindIcon size={16} />
            </ThemeIcon>
            <Text size="sm" fw={600}>
              {known ? t(`names.${catalog.name}`) : catalog.name}
            </Text>
            <Badge size="sm" variant="light" color="gray">
              {shownCount(catalog)}
            </Badge>
            {known && (
              <Text size="xs" c="dimmed" className={classes.kindAbout}>
                {t(`about.${catalog.name}`)}
              </Text>
            )}
          </UnstyledButton>
        );
      })}
    </nav>
  );
};

/** One project's catalogs: the rail of kinds beside the chosen kind's entries. */
const ProjectCatalogs = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const catalogs = useCatalogs(projectId);
  const all = catalogs.data?.catalogs ?? [];
  const names = all.length === 0 ? [...CATALOG_NAMES] : all.map((catalog) => catalog.name);
  const [name, show] = useViewParam<string>("catalog", names);
  const pluginMissing = catalogs.error instanceof ApiError && catalogs.error.code === ERROR_CODES.pluginMissing;
  return (
    <QueryState isPending={catalogs.isPending} error={catalogs.error} hasData={catalogs.data !== undefined} onRetry={() => void catalogs.refetch()} {...(pluginMissing ? { failureMessage: t("pluginMissing") } : {})}>
      <div className={classes.layout}>
        <KindRail catalogs={all} name={name} onName={show} />
        <CatalogBrowser projectId={projectId} catalogs={all} name={name} onName={show} />
      </div>
    </QueryState>
  );
};

/**
 * Every catalog a shift draws on, in one place of its own: ready work, what to collect, the checks
 * to pass, the cases worth a test and the shapes receipts take. Shipped entries and the person's
 * own show for every project; the team's come from the project the page is set to.
 */
export const CatalogsPage = () => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const projects = useProjects();
  const [search, setSearch] = useSearchParams();
  const ready = (projects.data?.projects ?? []).filter((project) => project.state === PROJECT_STATES.ready);
  const asked = search.get(CATALOG_PROJECT_PARAM);
  const project = ready.find((candidate) => candidate.id === asked) ?? ready[0];
  const choose = (id: string) => {
    setSearch((current) => ({ ...Object.fromEntries(current), [CATALOG_PROJECT_PARAM]: id }), { replace: true });
  };
  return (
    <Stack gap="lg" data-testid="catalogs-page">
      <PageHeading name={t("title")} info={t("page.intro")} />
      <QueryState isPending={projects.isPending} error={projects.error} hasData={projects.data !== undefined} onRetry={() => void projects.refetch()}>
        {project === undefined ? (
          <StateView state={{ kind: "empty", message: t("page.needsProject") }} />
        ) : (
          <Stack gap="md">
            <Group gap="sm" wrap="wrap" align="flex-end">
              <Select
                label={t("page.project")}
                description={t("page.projectHelp")}
                data={ready.map((candidate) => ({ value: candidate.id, label: candidate.name }))}
                value={project.id}
                onChange={(value) => { if (value !== null) choose(value); }}
                allowDeselect={false}
                w={320}
                maw="100%"
                data-testid="catalogs-project"
              />
            </Group>
            <ProjectCatalogs key={project.id} projectId={project.id} />
          </Stack>
        )}
      </QueryState>
    </Stack>
  );
};
