import { CATALOG_SOURCES, type CatalogEntry } from "@contracts/catalogs";
import { NAMESPACES } from "@core/constants";
import { Badge } from "@mantine/core";
import { useTranslation } from "react-i18next";

/** The badge that says where an entry comes from. */
export const SourceBadge = ({ entry }: Readonly<{ entry: Pick<CatalogEntry, "source" | "sourceLabel"> }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const colours = { [CATALOG_SOURCES.shipped]: "gray", [CATALOG_SOURCES.team]: "blue", [CATALOG_SOURCES.person]: "grape", [CATALOG_SOURCES.folder]: "teal" } as const;
  return (
    <Badge size="xs" variant="light" color={colours[entry.source]} title={t(`sourceHelp.${entry.source}`, { name: entry.sourceLabel ?? "" })} data-testid="entry-source" data-source={entry.source}>
      {t(`sources.${entry.source}`)}
    </Badge>
  );
};
