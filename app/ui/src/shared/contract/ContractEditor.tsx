import type { PlanSection } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Text } from "@mantine/core";
import { useOpenerFocus } from "@shared/hooks/use-return-focus";
import type { EditedList } from "@shared/plans/edited-list";
import { IconPlus } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import classes from "./contract.module.css";
import { ContractSection } from "./ContractSection";
import { NO_SECTION } from "./section";
import { SectionForm } from "./SectionForm";

/** The part being written: the opening, a new section, or one by its heading. */
type Written = { readonly part: "opening" | "new" } | { readonly part: "section"; readonly heading: string };

/** The contract of a list: what binds every item, part by part, each changed where it stands, and above them, where a long contract does not hide it, the way to add one. One that can only be read has no `list`. */
export const ContractEditor = ({ list, opening, sections }: Readonly<{
  /** The list its parts are changed on; null once nothing changes any more. */
  list: EditedList | null;
  /** The words above the first section; left out by a core that does not send them. */
  opening: PlanSection | undefined;
  sections: readonly PlanSection[];
}>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const [written, setWritten] = useState<Written | null>(null);
  const isAdding = written?.part === "new";
  const addButton = useOpenerFocus(isAdding);
  const close = () => { setWritten(null); };
  const shared = { list, taken: sections.map((section) => section.heading) };
  // An opening nobody wrote is worth a line only where it can still be written.
  const opens = opening !== undefined && (list !== null || opening.text !== "") ? opening : null;
  return (
    <div className={classes.contract} data-testid="plan-contract">
      {list !== null && (
        <div className={classes.section}>
          {isAdding ? (
            <SectionForm {...shared} list={list} part="new" section={NO_SECTION} onClose={close} />
          ) : (
            <Group justify="flex-end">
              <Button ref={addButton} size="xs" variant="light" leftSection={<IconPlus size={14} />} onClick={() => { setWritten({ part: "new" }); }}>
                {t("edit.addSection")}
              </Button>
            </Group>
          )}
        </div>
      )}
      {opens === null && sections.length === 0 && list === null && <Text size="sm" c="dimmed">{t("section.none")}</Text>}
      {opens !== null && <ContractSection {...shared} section={opens} place={null} editing={written?.part === "opening"} onEdit={(editing) => { setWritten(editing ? { part: "opening" } : null); }} />}
      {sections.map((section, index) => (
        <ContractSection key={section.heading} {...shared} section={section} place={{ at: index + 1, of: sections.length }} editing={written?.part === "section" && written.heading === section.heading} onEdit={(editing) => { setWritten(editing ? { part: "section", heading: section.heading } : null); }} />
      ))}
    </div>
  );
};
