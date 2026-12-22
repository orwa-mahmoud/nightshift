import type { ProposalResponse } from "@contracts/board";
import { NAMESPACES } from "@core/constants";
import { Badge } from "@mantine/core";
import { useTranslation } from "react-i18next";

const COLOURS = { agrees: "teal", disagrees: "red", none: "gray" } as const;

/** Where an answer leaves the proposal: held as it stands, not held, or without a position. */
export const positionOf = ({ agrees }: ProposalResponse): keyof typeof COLOURS => {
  if (agrees === null) return "none";
  return agrees ? "agrees" : "disagrees";
};

/** An answer's position, with who gave it where `name` says so. */
export const PositionBadge = ({ response, name }: Readonly<{ response: ProposalResponse; name?: string }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const position = positionOf(response);
  const said = t(`board.compare.positions.${position}`);
  return (
    <Badge size="xs" variant="light" color={COLOURS[position]} style={{ flex: "none" }}>
      {name === undefined ? said : `${name} · ${said}`}
    </Badge>
  );
};
