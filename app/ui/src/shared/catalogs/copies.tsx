import { type CatalogCopy, COPY_FATES, COPY_KINDS } from "@contracts/catalogs";
import { NAMESPACES } from "@core/constants";
import { Text } from "@mantine/core";
import { useTranslation } from "react-i18next";
import { useCatalogTitle } from "./words";

/** Whether one set for every project makes it unneeded; one that differs stays the project's own. */
export const isUnneeded = ({ fate }: CatalogCopy): boolean => fate !== COPY_FATES.own;

/** What a project keeps, by its name: an entry's title, or which setting it is, and the catalog it belongs to. */
export const CopyName = ({ copy: { kind, title, catalog } }: Readonly<{ copy: CatalogCopy }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const catalogTitle = useCatalogTitle();
  return (
    <>
      <bdi>{kind === COPY_KINDS.entry ? title : t(`copies.${kind}`)}</bdi> · {catalogTitle(catalog)}
      {kind !== COPY_KINDS.entry && (
        <Text size="xs" c="dimmed" dir="ltr" style={{ whiteSpace: "pre-line", overflowWrap: "anywhere" }}>
          {title}
        </Text>
      )}
    </>
  );
};
