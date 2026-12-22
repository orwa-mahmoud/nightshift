import type { Draft } from "@contracts/drafts";
import { NAMESPACES } from "@core/constants";
import { Alert, Anchor, Text } from "@mantine/core";
import { useTranslation } from "react-i18next";
import { TakenBy } from "./TakenBy";

/** Drafts that just left the list of waiting ones: into a plan, or dropped. */
export interface Leaving {
  readonly to: "planned" | "dropped";
  readonly drafts: readonly string[];
}

/** Where the drafts that just left the list went, with the way to them. */
export const Went = ({ projectId, leaving, drafts, onSeeDropped, onClose }: Readonly<{ projectId: string; leaving: Leaving; drafts: readonly Draft[]; onSeeDropped: () => void; onClose: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.drafts);
  const taken = drafts.find((draft) => draft.id === leaving.drafts[0]);
  const many = leaving.drafts.length > 1;
  return (
    <Alert color="teal" variant="light" role="status" withCloseButton onClose={onClose}>
      <Text size="sm">
        {t(`went.${leaving.to}${many ? "Many" : ""}`, { number: leaving.drafts.length })}{" "}
        {leaving.to === "dropped" ? (
          <Anchor component="button" type="button" size="sm" onClick={onSeeDropped}>
            {t("went.see")}
          </Anchor>
        ) : (
          taken !== undefined && <TakenBy projectId={projectId} draft={taken} />
        )}
      </Text>
    </Alert>
  );
};
