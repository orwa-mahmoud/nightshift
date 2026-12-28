import { type AgentFinding, type AgentReview, AGENT_VERDICTS, type ShiftDetail, type ShiftItem } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Badge, Group, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { RecordFileLink } from "@shared/records/RecordFileLink";
import { RecordPart } from "@shared/records/RecordPart";
import { withKeys } from "@shared/ui/keys";
import { useTranslation } from "react-i18next";
import { useSeatWords } from "./competition-words";
import { ItemCompetitionCard } from "./Competitions";

/** What was judged of one item: the reviews other agents made of it, the newest first, and its competition once somebody worked in it. */
export const reviewsOfItem = (shift: ShiftDetail, item: ShiftItem) => {
  const reviews = shift.agentReviews.filter(({ itemId }) => itemId === item.id).toReversed();
  const competition = shift.competitions.find(({ itemId }) => itemId === item.id);
  return { reviews, competition, open: reviews.flatMap(({ findings }) => findings).filter(({ settled }) => !settled).length };
};

const VERDICT_COLOURS = { [AGENT_VERDICTS.approved]: "teal", [AGENT_VERDICTS.changesRequested]: "orange" } as const;

/** One finding of a Reviewer: how much it weighs, what it says, and what became of it. */
const Finding = ({ finding }: Readonly<{ finding: AgentFinding }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { serious, text, settled, fixedIn, setAside } = finding;
  const became = (): string => {
    if (fixedIn !== null) return t("itemReviews.fixedIn", { number: fixedIn });
    if (setAside !== null) return t("itemReviews.setAside", { why: setAside });
    return t(settled ? "itemReviews.closed" : "itemReviews.open");
  };
  return (
    <Group component="li" gap="sm" wrap="nowrap" align="flex-start" data-testid="reviewer-finding" data-settled={settled}>
      <Badge size="sm" variant="light" color={serious ? "red" : "gray"} style={{ flex: "none" }} miw="max-content">{t(serious ? "itemReviews.serious" : "itemReviews.minor")}</Badge>
      <Stack gap={2} miw={0}>
        <Text size="sm" dir="auto" style={{ overflowWrap: "anywhere" }}>{text}</Text>
        <Text size="xs" c={settled ? "dimmed" : "orange"} style={{ overflowWrap: "anywhere" }}>{became()}</Text>
      </Stack>
    </Group>
  );
};

/** One review: who made it, its verdict, and every finding. */
const Review = ({ projectId, review }: Readonly<{ projectId: string; review: AgentReview }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const seatWords = useSeatWords(projectId);
  const { number, reviewer, verdict, at, findings, unread, path } = review;
  const by = [...(reviewer === "" ? [] : [seatWords(reviewer)]), ...(at === "" ? [] : [format.span(at)])].join(" · ");
  return (
    <RecordPart
      title={t("itemReviews.review", { number })}
      part="review"
      aside={<Badge size="sm" variant="light" color={verdict === null ? "blue" : VERDICT_COLOURS[verdict]} miw="max-content">{t(verdict === null ? "itemReviews.noVerdict" : `itemReviews.verdicts.${verdict}`)}</Badge>}
    >
      <Group justify="space-between" gap="xs">
        <Text size="xs" c="dimmed"><bdi>{by}</bdi></Text>
        <RecordFileLink projectId={projectId} path={path} size="xs">{t("itemReviews.page")}</RecordFileLink>
      </Group>
      {findings.length === 0 && unread.length === 0 && <Text size="sm" c="dimmed">{t("itemReviews.nothingFound")}</Text>}
      {findings.length > 0 && (
        <Stack component="ul" gap="sm" m={0} p={0} style={{ listStyle: "none" }}>
          {findings.map((finding) => <Finding key={finding.number} finding={finding} />)}
        </Stack>
      )}
      {withKeys(unread, (line) => line).map(({ key, item: line }) => <Text key={key} size="sm" dir="auto" style={{ overflowWrap: "anywhere" }}>{line}</Text>)}
    </RecordPart>
  );
};

/** The Judges' votes and verdict on an item, then what each Reviewer found. */
export const ItemReviews = ({ projectId, shift, item }: Readonly<{ projectId: string; shift: ShiftDetail; item: ShiftItem }>) => {
  const { reviews, competition } = reviewsOfItem(shift, item);
  return (
    <Stack gap="md">
      {competition !== undefined && <ItemCompetitionCard projectId={projectId} shift={shift} competition={competition} />}
      {reviews.map((review) => <Review key={review.number} projectId={projectId} review={review} />)}
    </Stack>
  );
};
