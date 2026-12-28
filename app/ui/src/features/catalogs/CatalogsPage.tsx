import { ERROR_CODES } from "@contracts/api";
import { PROFILES_CATALOG, type Catalog } from "@contracts/catalogs";
import { NAMESPACES } from "@core/constants";
import { Badge, Stack, Text, ThemeIcon, UnstyledButton } from "@mantine/core";
import { ApiError } from "@shared/api/client";
import { useCatalogs } from "@shared/catalogs/api";
import { profilePath } from "@shared/catalogs/profile-path";
import { CATALOG_NAMES, useCatalogTitle } from "@shared/catalogs/words";
import { useViewParam } from "@shared/hooks/use-view-param";
import { isCatalogName } from "@shared/catalogs/words";
import { PageHeading } from "@shared/ui/PageActions";
import { QueryState } from "@shared/ui/QueryState";
import { useTranslation } from "react-i18next";
import { Navigate, useSearchParams } from "react-router";
import { CatalogBrowser } from "./CatalogBrowser";
import classes from "./catalogs.module.css";
import { kindColour, kindIcon } from "./kinds";

/** The part of the address that names the kind shown. */
const KIND_PARAM = "catalog";

/** How many entries of a catalog show without the hidden ones. */
const shownCount = (catalog: Catalog): number => catalog.entries.filter((entry) => entry.hiddenFor.length === 0).length;

/** The kinds of catalog, each a press that shows it, with how many entries it holds. */
const KindRail = ({ catalogs, name, onName }: Readonly<{ catalogs: readonly Catalog[]; name: string; onName: (name: string) => void }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const titleOf = useCatalogTitle();
  return (
    <nav className={classes.rail} aria-label={t("page.kinds")} data-testid="catalog-kinds">
      {catalogs.map((catalog) => {
        const KindIcon = kindIcon(catalog.name);
        return (
          <UnstyledButton key={catalog.name} className={classes.kind} data-active={catalog.name === name} aria-current={catalog.name === name ? "page" : undefined} onClick={() => { onName(catalog.name); }} data-testid="catalog-kind" data-catalog={catalog.name}>
            <ThemeIcon size={30} radius="md" variant="light" color={kindColour(catalog.name)} aria-hidden>
              <KindIcon size={16} />
            </ThemeIcon>
            <Text size="sm" fw={600}>
              {titleOf(catalog.name)}
            </Text>
            <Badge size="sm" variant="light" color="gray">
              {shownCount(catalog)}
            </Badge>
          </UnstyledButton>
        );
      })}
    </nav>
  );
};

/**
 * Every catalog a shift draws on, in one place for every project: ready work, what to collect, the
 * checks to pass, the cases worth a test, the shapes receipts and plan items take, the contracts a
 * plan carries and what a morning report shows. It shows what Nightshift ships and the person's own
 * entries; a project takes from it when its plan is made. The profiles are in Settings, and a link
 * to them goes there.
 */
export const CatalogsPage = () => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const catalogs = useCatalogs(null);
  const all = catalogs.data?.catalogs ?? [];
  const kinds = all.filter((catalog) => catalog.name !== PROFILES_CATALOG);
  const names = all.length === 0 ? CATALOG_NAMES.filter((each) => each !== PROFILES_CATALOG) : kinds.map((catalog) => catalog.name);
  const [name, show] = useViewParam<string>(KIND_PARAM, names);
  const [params] = useSearchParams();
  const pluginMissing = catalogs.error instanceof ApiError && catalogs.error.code === ERROR_CODES.pluginMissing;
  if (params.get(KIND_PARAM) === PROFILES_CATALOG) return <Navigate to={profilePath()} replace />;
  return (
    <Stack gap="lg" data-testid="catalogs-page">
      <PageHeading name={t("title")} info={isCatalogName(name) ? <>{t("page.intro")}<br /><br />{t(`about.${name}`)}</> : t("page.intro")} />
      <QueryState isPending={catalogs.isPending} error={catalogs.error} hasData={catalogs.data !== undefined} onRetry={() => void catalogs.refetch()} {...(pluginMissing ? { failureMessage: t("pluginMissing") } : {})}>
        <div className={classes.layout}>
          <KindRail catalogs={kinds} name={name} onName={show} />
          <CatalogBrowser place={null} catalogs={all} name={name} onName={show} />
        </div>
      </QueryState>
    </Stack>
  );
};
