import type { ProjectRecords, RecordsTrouble } from "@contracts/projects";
import { RECORDS_CHOSEN_BY, RECORDS_TROUBLES } from "@contracts/projects";
import { NAMESPACES } from "@core/constants";
import { leftToRight } from "@core/direction";
import { Text } from "@mantine/core";
import { useTranslation } from "react-i18next";

/** Why the folder chosen for a project's records cannot be used, and what to do about it, in plain words that name the folder. */
export const RecordsTroubleWords = ({ records, trouble }: Readonly<{ records: ProjectRecords; trouble: RecordsTrouble }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const folder = leftToRight(records.folder);
  if (trouble.kind === RECORDS_TROUBLES.badLink) return <Text size="sm">{t("records.trouble.badLink")}</Text>;
  if (trouble.kind === RECORDS_TROUBLES.unaccepted) return <Text size="sm">{t("records.trouble.unaccepted", { folder })}</Text>;
  const [earlier] = records.before;
  if (trouble.left !== null) return <Text size="sm">{t("records.trouble.left", { folder, left: leftToRight(trouble.left) })}</Text>;
  return (
    <>
      <Text size="sm">{t(records.chosenBy === RECORDS_CHOSEN_BY.link ? "records.trouble.linkGone" : "records.trouble.gone", { folder })}</Text>
      <Text size="sm" c="dimmed">{t("records.trouble.goneHelp")}</Text>
      {earlier !== undefined && <Text size="sm" c="dimmed">{t("records.trouble.earlier", { folder: leftToRight(earlier) })}</Text>}
    </>
  );
};
