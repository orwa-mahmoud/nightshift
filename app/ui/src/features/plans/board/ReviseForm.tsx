import type { Proposal } from "@contracts/board";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack, Textarea } from "@mantine/core";
import { useTranslation } from "react-i18next";
import { BoardProblem } from "./BoardProblem";
import { latestRevision, withEditBlock, writtenAsEdits } from "./requests";
import type { BoardChanger } from "./use-board";
import { usePendingCall } from "@shared/hooks/use-pending-call";
import { plainWords } from "@shared/markdown/parse";

/** A new revision of the proposal's text, from its latest one; the earlier ones stay to compare. */
export const ReviseForm = ({ proposal, draft, onDraft, change, onDone }: Readonly<{
  proposal: Proposal;
  /** What the person typed and did not save yet; null while the latest revision stands as it is. */
  draft: string | null;
  onDraft: (text: string | null) => void;
  change: BoardChanger;
  onDone: () => void;
}>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const latest = latestRevision(proposal)?.text ?? "";
  const text = draft ?? latest;
  const call = usePendingCall("board.revise");
  const unchanged = text.trim() === "" || text === latest;
  const save = () => {
    void call.run(() => change({ op: "revise", id: proposal.id, text })).then((done) => {
      if (!done) return;
      onDraft(null);
      onDone();
    });
  };
  return (
    <form onSubmit={(event) => { event.preventDefault(); if (!unchanged) save(); }}>
      <Stack gap="xs">
        <Textarea label={t("board.revise.label")} aria-label={t("board.revise.labelOf", { title: plainWords(proposal.title) })} value={text} onChange={(event) => { onDraft(event.currentTarget.value); }} readOnly={call.pending} autosize minRows={3} dir="auto" />
        <Group gap="xs">
          <Button type="submit" size="xs" disabled={unchanged} loading={call.pending}>
            {t("board.revise.save")}
          </Button>
          {writtenAsEdits(proposal.scope) && (
            <Button size="xs" variant="subtle" onClick={() => { onDraft(withEditBlock(text)); }}>
              {t("board.add.editBlock")}
            </Button>
          )}
        </Group>
        <BoardProblem error={call.error} />
      </Stack>
    </form>
  );
};
