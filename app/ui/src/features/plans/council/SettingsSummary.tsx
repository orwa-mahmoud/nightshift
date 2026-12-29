import type { CouncilSettings } from "@contracts/council";
import { NAMESPACES } from "@core/constants";
import { useTranslation } from "react-i18next";

/** How a council works in three lines: how far it goes alone, who changes the plan and who checks a change. */
export const SettingsSummary = ({ settings }: Readonly<{ settings: CouncilSettings }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const rows = [
    { name: t("council.settings.autonomy"), value: t(`council.settings.autonomies.${settings.autonomy}`) },
    { name: t("council.settings.editing"), value: t(`council.settings.editings.${settings.editing.mode}`) },
    { name: t("council.settings.verifying"), value: t(`council.settings.verifyings.${settings.verifying.mode}`) },
  ];
  return rows.map(({ name, value }) => <div key={name}>{`${name}: ${value}`}</div>);
};
