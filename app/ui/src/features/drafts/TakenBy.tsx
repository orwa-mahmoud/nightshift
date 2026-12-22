import type { Draft } from "@contracts/drafts";
import { Anchor } from "@mantine/core";
import { planTaken } from "@shared/decisions/went-to";
import { Inlines } from "@shared/markdown/Blocks";
import { parseInline } from "@shared/markdown/parse";
import { recordLinks } from "@shared/records/paths";
import { Link } from "react-router";

/** The plan that took a draft, leading to its page; a shift's list, or any other record, leads to the record itself. */
export const TakenBy = ({ projectId, draft }: Readonly<{ projectId: string; draft: Draft }>) => {
  const plan = planTaken(projectId, draft.plan);
  if (plan === null) return <Inlines inline={parseInline(draft.plan)} context={recordLinks(projectId, draft.path)} />;
  return (
    <Anchor component={Link} to={plan.link} inherit>
      <bdi>{plan.title}</bdi>
    </Anchor>
  );
};
