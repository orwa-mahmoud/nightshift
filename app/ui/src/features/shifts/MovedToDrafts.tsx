import type { CarriedRecord } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Anchor } from "@mantine/core";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { movedPath } from "./moved-work";

/** Where an item's state stands, once the item became a draft: that it moved, as the link to the draft. */
export const MovedToDrafts = ({ projectId, draft }: Readonly<{ projectId: string; draft: CarriedRecord }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  return (
    <Anchor component={Link} to={movedPath(projectId, draft)} size="xs" fw={600} title={draft.title} style={{ flex: "none" }} onClick={(event) => { event.stopPropagation(); }} data-testid="item-moved">
      {t("item.moved")}
    </Anchor>
  );
};
