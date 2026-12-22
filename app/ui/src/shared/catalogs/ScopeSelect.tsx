import type { CatalogScope } from "@contracts/catalogs";
import { NAMESPACES } from "@core/constants";
import { Select } from "@mantine/core";
import { useTranslation } from "react-i18next";

/** Which catalog a change writes to, from the folders the page can write; nothing to choose when there is one. */
export const ScopeSelect = ({ label, scopes, value, onChange }: Readonly<{ label: string; scopes: readonly CatalogScope[]; value: CatalogScope; onChange: (scope: CatalogScope) => void }>) => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  if (scopes.length === 1) return null;
  return (
    <Select
      label={label}
      value={value}
      onChange={(next) => { onChange(scopes.find((candidate) => candidate === next) ?? value); }}
      data={scopes.map((candidate) => ({ value: candidate, label: t(`scopes.${candidate}`) }))}
      allowDeselect={false}
    />
  );
};
