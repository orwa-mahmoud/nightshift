import { Checkbox } from "@mantine/core";
import { useTranslation } from "react-i18next";

/** Chooses every row of a list at once, or none. Nothing for a list of one, whose own tick does it. */
export const ChooseAll = ({ all, chosen, onChange }: Readonly<{ all: readonly string[]; chosen: readonly string[]; onChange: (chosen: readonly string[]) => void }>) => {
  const { t } = useTranslation();
  if (all.length < 2) return null;
  const picked = all.filter((key) => chosen.includes(key)).length;
  return (
    <Checkbox
      label={t("chooseAll", { count: all.length })}
      checked={picked === all.length}
      indeterminate={picked > 0 && picked < all.length}
      onChange={(event) => { onChange(event.currentTarget.checked ? all : []); }}
    />
  );
};
