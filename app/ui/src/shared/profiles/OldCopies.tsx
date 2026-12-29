import { PROFILE_REVIEW_KINDS, type ProfileReview, type ProfileReviewKind } from "@contracts/catalogs";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { Section } from "@shared/ui/Section";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { ProfileReviewDialog } from "./ProfileReviewDialog";
import { useProfileReview } from "./review";

/** How many plans, running shifts and paused shifts a review lists, as one phrase. */
const useCounted = () => {
  const { t } = useTranslation(NAMESPACES.plans);
  const format = useFormat();
  return ({ targets }: ProfileReview): string => {
    const count = (kind: ProfileReviewKind) => targets.filter((target) => target.kind === kind).length;
    return format.list(Object.values(PROFILE_REVIEW_KINDS).flatMap((kind) => (count(kind) === 0 ? [] : [t(`profileReview.kinds.${kind}.count`, { count: count(kind) })])));
  };
};

interface Props {
  /** The project the profile is read in; null for one of the person's own, which any project may use. */
  readonly projectId: string | null;
  readonly profile: { readonly key: string; readonly title: string };
  /** The plan whose page says it: the line then speaks of that plan alone. */
  readonly ofPlan?: boolean;
}

/** One quiet line while plans or shifts hold an older copy of a profile, with the button that shows what applying it would change. Nothing opens by itself. */
export const OldCopies = ({ projectId, profile, ofPlan = false }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const review = useProfileReview(projectId, profile.key).data;
  const counted = useCounted();
  const [opened, setOpened] = useState(false);
  if (review === undefined || review.targets.length === 0) return null;
  const line = (
    <Group gap="xs" data-testid="old-copies">
      <Text size="sm" c="dimmed">
        {ofPlan ? t("profileReview.planChanged", { profile: profile.title }) : t("profileReview.old", { what: counted(review) })}
      </Text>
      <Button size="compact-xs" variant="light" onClick={() => { setOpened(true); }}>
        {t("profileReview.open")}
      </Button>
      <ProfileReviewDialog projectId={projectId} profile={profile} review={review} opened={opened} onClose={() => { setOpened(false); }} />
    </Group>
  );
  // On a plan's page nothing is behind it; on a profile's card the card is.
  return ofPlan ? <Section>{line}</Section> : line;
};
