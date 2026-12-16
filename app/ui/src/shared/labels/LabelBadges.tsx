import type { Label, LabelsResponse } from "@contracts/drafts";
import { Badge, Group } from "@mantine/core";
import { IconFlag } from "@tabler/icons-react";
import { labelName } from "./use-labels";

const colourOf = (labels: readonly Label[], key: string): string => {
  const colour = labels.find((label) => label.key === key)?.color ?? "";
  return colour === "" ? "gray" : colour;
};

/** A record's priority and tags as small badges, each by its name; the colour only repeats what the word says. */
export const LabelBadges = ({ labels, priority, tags }: Readonly<{ labels: LabelsResponse; priority: string | null; tags: readonly string[] }>) => {
  if (priority === null && tags.length === 0) return null;
  return (
    <Group gap={4} data-testid="labels">
      {priority !== null && (
        <Badge size="sm" variant="light" color={colourOf(labels.priorities, priority)} leftSection={<IconFlag size={10} />} data-priority={priority}>
          {labelName(labels.priorities, priority)}
        </Badge>
      )}
      {tags.map((tag) => (
        <Badge key={tag} size="sm" variant="outline" color={colourOf(labels.tags, tag)} data-tag={tag}>
          {labelName(labels.tags, tag)}
        </Badge>
      ))}
    </Group>
  );
};
