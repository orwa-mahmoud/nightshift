import type { CarriedRecord, ItemState, ShiftItem } from "@contracts/shifts";
import { ITEM_STATES } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Anchor, Text } from "@mantine/core";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { movedPath } from "./moved-work";
import { plainWords } from "@shared/markdown/parse";

/** The colour each state of an item is shown in, by its name. */
const ITEM_COLOURS: Readonly<Record<ItemState, string>> = {
  [ITEM_STATES.open]: "gray",
  [ITEM_STATES.ticked]: "teal",
  [ITEM_STATES.stopped]: "orange",
};

/** An open item that has started and is not done yet. */
const WORKING_COLOUR = "blue";

/** An item that became a draft of the project when its shift was archived. */
const MOVED_COLOUR = "indigo";

interface Standing {
  readonly item: ShiftItem;
  /** The draft it became when its shift was archived. */
  readonly draft: CarriedRecord | undefined;
  /** Whether somebody works on it now. */
  readonly working?: boolean;
}

/** The colour of how an item stands. */
export const standingColour = ({ item, draft, working = false }: Standing): string => {
  if (draft !== undefined) return MOVED_COLOUR;
  if (working) return WORKING_COLOUR;
  return ITEM_COLOURS[item.closing === null ? item.state : ITEM_STATES.open];
};

/** How an item stands, in a word: its state, how it was closed, or that it moved, as the link to the draft it became. */
export const ItemStanding = ({ projectId, ...standing }: Readonly<Standing & { projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { item, draft, working = false } = standing;
  if (draft !== undefined) {
    return (
      <Anchor component={Link} to={movedPath(projectId, draft)} size="xs" fw={600} title={plainWords(draft.title)} style={{ flex: "none" }} onClick={(event) => { event.stopPropagation(); }}>
        {t("item.moved")}
      </Anchor>
    );
  }
  const stands = item.closing === null ? t(`item.${item.state}`) : t(`closings.${item.closing}`);
  return (
    <Text size="xs" fw={600} c={standingColour(standing)} style={{ flex: "none" }}>
      {working ? t("item.working") : stands}
    </Text>
  );
};
