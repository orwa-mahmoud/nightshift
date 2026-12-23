import { NAMESPACES } from "@core/constants";
import { Button } from "@mantine/core";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";

/** How many rows a long list shows before the rest wait behind a click. */
const FOLDED_ROWS = 5;

/** A list's first rows, and the rest one click away; each rendered row carries its own key. */
export const Folded = <T,>({ items, rows = FOLDED_ROWS, children }: Readonly<{ items: readonly T[]; rows?: number; children: (item: T) => ReactNode }>) => {
  const { t } = useTranslation(NAMESPACES.common);
  const [all, setAll] = useState(false);
  const shown = all ? items : items.slice(0, rows);
  return (
    <>
      {shown.map(children)}
      {items.length > rows && (
        <Button variant="subtle" size="xs" style={{ alignSelf: "flex-start" }} onClick={() => { setAll((open) => !open); }}>
          {all ? t("longText.less") : t("longText.all", { count: items.length })}
        </Button>
      )}
    </>
  );
};
