import type { Draft } from "@contracts/drafts";
import { NAMESPACES } from "@core/constants";
import { Alert, Anchor, Text } from "@mantine/core";
import { projectShiftPath } from "@shared/project-tabs";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { TakenBy } from "./TakenBy";

/** Drafts that just moved: into a plan, out of the list, back on it, in from GitHub, or to the archived shift one came from. */
export interface Leaving {
  readonly to: "planned" | "dropped" | "open" | "imported" | "closed";
  /** The drafts, by id; by title for those from GitHub. */
  readonly drafts: readonly string[];
  /** The archived shift a closed draft is with now. */
  readonly shiftId?: string | null;
}

/** Where the drafts that just moved went, with the way to them. */
export const Went = ({ projectId, leaving, drafts, onSee, onClose }: Readonly<{ projectId: string; leaving: Leaving; drafts: readonly Draft[]; /** Shows the list that holds them; null while it is the one shown. */ onSee: (() => void) | null; onClose: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.drafts);
  const taken = drafts.find((draft) => draft.id === leaving.drafts[0]);
  const number = leaving.drafts.length;
  const said = (): string => {
    if (leaving.to === "open") return t("went.open");
    if (leaving.to === "closed") return t("went.closed");
    if (leaving.to === "imported") return t("went.imported", { number });
    return number > 1 ? t(`went.${leaving.to}Many`, { number }) : t(`went.${leaving.to}`, { number });
  };
  return (
    <Alert color="teal" variant="light" role="status" withCloseButton onClose={onClose}>
      <Text size="sm">
        {said()} {leaving.to === "planned" && taken !== undefined && <TakenBy projectId={projectId} draft={taken} />}
        {typeof leaving.shiftId === "string" && (
          <Anchor component={Link} to={projectShiftPath(projectId, leaving.shiftId)} size="sm">
            {t("went.seeShift")}
          </Anchor>
        )}
        {leaving.to !== "planned" && onSee !== null && (
          <Anchor component="button" type="button" size="sm" onClick={onSee}>
            {t(leaving.to === "dropped" ? "went.see" : "went.seeOpen")}
          </Anchor>
        )}
      </Text>
    </Alert>
  );
};
