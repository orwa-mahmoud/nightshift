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
  /** Whether anybody has worked it; left out, it has once it has a receipt. */
  readonly started?: boolean;
}

/** The colour of how an item stands. */
export const standingColour = ({ item, draft, working = false }: Standing): string => {
  if (draft !== undefined) return MOVED_COLOUR;
  if (working) return WORKING_COLOUR;
  return ITEM_COLOURS[item.closing === null ? item.state : ITEM_STATES.open];
};

/** How an item stands, in a word: its state, how it was closed, or that it moved, as the link to the draft it became. */
export const ItemStanding = ({ projectId, size = "xs", ...standing }: Readonly<Standing & { projectId: string; size?: "xs" | "sm" }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { item, draft, working = false, started = item.receiptId !== null } = standing;
  if (draft !== undefined) {
    return (
      <Anchor component={Link} to={movedPath(projectId, draft)} size={size} fw={600} title={plainWords(draft.title)} style={{ flex: "none" }} onClick={(event) => { event.stopPropagation(); }}>
        {t("item.moved")}
      </Anchor>
    );
  }
  const standsAs = (): string => {
    if (item.closing !== null) return t(`closings.${item.closing}`);
    if (working) return t("item.working");
    return item.state === ITEM_STATES.open && !started ? t("item.notStarted") : t(`item.${item.state}`);
  };
  return (
    <Text size={size} fw={600} c={standingColour(standing)} data-short style={{ flex: "none" }}>
      {standsAs()}
    </Text>
  );
};
