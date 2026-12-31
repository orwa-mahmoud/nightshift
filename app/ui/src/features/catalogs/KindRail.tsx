import type { Catalog, CatalogEntry } from "@contracts/catalogs";
import { NAMESPACES } from "@core/constants";
import { Badge, Text, ThemeIcon, UnstyledButton } from "@mantine/core";
import { useCatalogTitle } from "@shared/catalogs/words";
import { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import classes from "./catalogs.module.css";
import { kindColour, kindIcon } from "./kinds";

/** The kinds of catalog, each a press that shows it, with how many entries it holds. */
export const KindRail = ({ catalogs, name, onName, counts }: Readonly<{ catalogs: readonly Catalog[]; name: string; onName: (name: string) => void; /** Which entries its number counts. */ counts: (entry: CatalogEntry) => boolean }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const titleOf = useCatalogTitle();
  /** Where the kinds are one row that scrolls sideways, the open one is brought in sight. */
  const rail = useRef<HTMLElement>(null);
  useEffect(() => { rail.current?.querySelector("[aria-current]")?.scrollIntoView({ block: "nearest", inline: "center" }); }, [name]);
  return (
    <nav ref={rail} className={classes.rail} aria-label={t("page.kinds")} data-testid="catalog-kinds">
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
              {catalog.entries.filter(counts).length}
            </Badge>
          </UnstyledButton>
        );
      })}
    </nav>
  );
};
