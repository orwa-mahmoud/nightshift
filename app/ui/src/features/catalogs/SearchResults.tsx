import type { Catalog } from "@contracts/catalogs";
import { NAMESPACES } from "@core/constants";
import { Stack, Text, Title } from "@mantine/core";
import { useCatalogTitle } from "@shared/catalogs/words";
import { StateView } from "@shared/ui/StateView";
import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import classes from "./catalogs.module.css";
import type { Ask } from "./change";
import { type TreeFilter, buildTree, entriesUnder } from "./tree";
import { CardGrid, type Sort } from "./CatalogTree";

interface Props {
  readonly catalogs: readonly Catalog[];
  readonly filter: TreeFilter;
  readonly sort: Sort;
  readonly onOpen: (catalog: string, key: string) => void;
  readonly onAsk: (catalog: string, ask: Ask) => void;
}

/** What a search finds in every catalog, each catalog's matches under its name. */
export const SearchResults = ({ catalogs, filter, sort, onOpen, onAsk }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const titleOf = useCatalogTitle();
  const everywhere = useMemo(
    () => catalogs.map((each) => ({ catalog: each, entries: entriesUnder(buildTree(each, filter)) })).filter((found) => found.entries.length > 0),
    [catalogs, filter],
  );
  return (
    <Stack gap="lg" data-testid="catalog-search">
      <Text size="sm" c="dimmed" role="status">
        {t("search.results", { count: everywhere.reduce((sum, found) => sum + found.entries.length, 0) })}
      </Text>
      {everywhere.length === 0 ? (
        <StateView state={{ kind: "empty", message: t("filter.none") }} />
      ) : (
        everywhere.map((found) => (
          <section key={found.catalog.name} className={classes.folder} data-testid="catalog-search-kind" data-catalog={found.catalog.name}>
            <Title order={3} size="h5" className={classes.folderHead}>
              {titleOf(found.catalog.name)}
            </Title>
            <CardGrid catalog={found.catalog} entries={found.entries} sort={sort} onOpen={onOpen} onAsk={onAsk} />
          </section>
        ))
      )}
    </Stack>
  );
};
