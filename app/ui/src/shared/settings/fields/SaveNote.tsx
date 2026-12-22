import { Text } from "@mantine/core";
import { Saved } from "../../ui/Saved";

/** What became of the last change to a setting, beside its field: that it was saved, or why it was refused. */
export const SaveNote = ({ isSaved, refusal }: Readonly<{ isSaved: boolean; refusal: string | null }>) =>
  refusal === null ? (
    <Saved shown={isSaved} />
  ) : (
    <Text size="xs" c="red" role="alert">
      {refusal}
    </Text>
  );
