import type { CouncilSettings } from "@contracts/council";
import { NAMESPACES } from "@core/constants";
import { useTranslation } from "react-i18next";

/** How a council works in three lines: how far it goes alone, who changes the plan and who checks a change. */
export const SettingsSummary = ({ settings }: Readonly<{ settings: CouncilSettings }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  return (
    <>
      <div>{`${t("council.settings.autonomy")}: ${t(`council.settings.autonomies.${settings.autonomy}`)}`}</div>
      <div>{`${t("council.settings.editing")}: ${t(`council.settings.editings.${settings.editing.mode}`)}`}</div>
      <div>{`${t("council.settings.verifying")}: ${t(`council.settings.verifyings.${settings.verifying.mode}`)}`}</div>
    </>
  );
};
