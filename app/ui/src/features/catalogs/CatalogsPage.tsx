import { ERROR_CODES } from "@contracts/api";
import { type CatalogEntry, PROFILES_CATALOG } from "@contracts/catalogs";
import { NAMESPACES } from "@core/constants";
import { Stack } from "@mantine/core";
import { ApiError } from "@shared/api/client";
import { useCatalogs } from "@shared/catalogs/api";
import { CATALOG_KIND_PARAM } from "@shared/catalogs/kind-param";
import { profilePath } from "@shared/catalogs/profile-path";
import { CATALOG_NAMES, isCatalogName } from "@shared/catalogs/words";
import { useAddressParams } from "@shared/hooks/use-address-params";
import { useViewParam } from "@shared/hooks/use-view-param";
import { projectTabPath } from "@shared/project-tabs";
import { PageHeading } from "@shared/ui/PageActions";
import { QueryState } from "@shared/ui/QueryState";
import { useTranslation } from "react-i18next";
import { Navigate } from "react-router";
import { CatalogBrowser } from "./CatalogBrowser";
import classes from "./catalogs.module.css";
import { CopiesNote } from "./CopiesNote";
import { KindRail } from "./KindRail";

/** The part of a saved address that names a project, whose own entries are in its pages. */
const PROJECT_PARAM = "project";

/** The rail counts what is not hidden. */
const isShown = (entry: CatalogEntry): boolean => entry.hiddenFor.length === 0;

/**
 * Every catalog a shift draws on, one set for every project: ready work, what to collect, the
 * checks to pass, the cases worth a test, the shapes receipts and plan items take, the contracts a
 * plan carries and what a morning report shows. A change made on it is for every project; what one
 * project keeps for itself is in that project's pages, where a link that names a project goes. The
 * profiles are in Settings, and a link to them goes there.
 */
export const CatalogsPage = () => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const [params] = useAddressParams();
  const catalogs = useCatalogs(null);
  const all = catalogs.data?.catalogs ?? [];
  const kinds = all.filter((catalog) => catalog.name !== PROFILES_CATALOG);
  const names = all.length === 0 ? CATALOG_NAMES.filter((each) => each !== PROFILES_CATALOG) : kinds.map((catalog) => catalog.name);
  const [name, show] = useViewParam<string>(CATALOG_KIND_PARAM, names);
  const pluginMissing = catalogs.error instanceof ApiError && catalogs.error.code === ERROR_CODES.pluginMissing;
  const project = params.get(PROJECT_PARAM);
  const kind = params.get(CATALOG_KIND_PARAM);
  if (project !== null && project !== "") {
    const ofKind = kind === null ? "" : `&${new URLSearchParams({ [CATALOG_KIND_PARAM]: kind }).toString()}`;
    return <Navigate to={`${projectTabPath(project, "catalogs")}${ofKind}`} replace />;
  }
  if (kind === PROFILES_CATALOG) return <Navigate to={profilePath()} replace />;
  return (
    <Stack gap="lg" data-testid="catalogs-page">
      <PageHeading name={t("title")} info={isCatalogName(name) ? <>{t("page.intro")}<br /><br />{t(`about.${name}`)}</> : t("page.intro")} />
      <CopiesNote />
      <QueryState isPending={catalogs.isPending} error={catalogs.error} hasData={catalogs.data !== undefined} onRetry={() => void catalogs.refetch()} {...(pluginMissing ? { failureMessage: t("pluginMissing") } : {})}>
        <div className={classes.layout}>
          <KindRail catalogs={kinds} name={name} onName={show} counts={isShown} />
          <CatalogBrowser place={null} catalogs={all} name={name} onName={show} />
        </div>
      </QueryState>
    </Stack>
  );
};
