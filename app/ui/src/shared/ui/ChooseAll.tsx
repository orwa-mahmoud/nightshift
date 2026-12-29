import { Checkbox, Paper } from "@mantine/core";
import { useTranslation } from "react-i18next";
import surfaces from "./surfaces.module.css";

/** Chooses every row of a list at once, or none. Nothing for a list of one, whose own tick does it. `onPage` gives it a surface of its own, where it stands on the page and not in a window or a panel. */
export const ChooseAll = ({ all, chosen, onChange, onPage = false }: Readonly<{ all: readonly string[]; chosen: readonly string[]; onChange: (chosen: readonly string[]) => void; onPage?: boolean }>) => {
  const { t } = useTranslation();
  if (all.length < 2) return null;
  const picked = all.filter((key) => chosen.includes(key)).length;
  const box = (
    <Checkbox
      label={t("chooseAll", { count: all.length })}
      checked={picked === all.length}
      indeterminate={picked > 0 && picked < all.length}
      onChange={(event) => { onChange(event.currentTarget.checked ? all : []); }}
    />
  );
  return onPage ? <Paper w="fit-content" px="sm" py={8} className={surfaces.glass}>{box}</Paper> : box;
};
