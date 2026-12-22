import { NAMESPACES } from "@core/constants";
import { Anchor, Select } from "@mantine/core";
import { MORE_PAGE_PATHS } from "@shared/more-pages";
import { useSkills } from "@shared/skills/api";
import { useSkillKeyGroups } from "@shared/skills/choices";
import { useClearButton } from "@shared/ui/use-clear-button";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

/** The skill of the person's library a prompt follows. One saved by a name the library does not hold stays, since the agent may have it itself. */
export const SkillField = ({ skill, onChange }: Readonly<{ skill: string; onChange: (skill: string) => void }>) => {
  const { t } = useTranslation(NAMESPACES.schedules);
  const { t: tCommon } = useTranslation();
  const clearButtonProps = useClearButton({ label: t("form.skill") });
  const skills = useSkills();
  const groups = useSkillKeyGroups(skills.data);
  const isOther = skill !== "" && !groups.some(({ items }) => items.some((item) => item.value === skill));
  const description = (): ReactNode => {
    if (skills.isPending) return tCommon("states.loading");
    if (skills.isError) return t("form.skillsUnread");
    if (isOther) return t("form.skillOther", { skill });
    if (groups.length > 0) return t("form.skillHint");
    return (
      <>
        {t("form.skillsNone")}{" "}
        <Anchor inherit component={Link} to={MORE_PAGE_PATHS.characters}>
          {t("form.openSkills")}
        </Anchor>
      </>
    );
  };
  return (
    <Select
      label={t("form.skill")}
      description={description()}
      data={[...groups, ...(isOther ? [{ value: skill, label: skill }] : [])]}
      value={skill === "" ? null : skill}
      onChange={(value) => { onChange(value ?? ""); }}
      disabled={groups.length === 0 && skill === ""}
      nothingFoundMessage={tCommon("states.noMatch")}
      searchable
      selectFirstOptionOnChange
      clearable
      clearButtonProps={clearButtonProps}
    />
  );
};
