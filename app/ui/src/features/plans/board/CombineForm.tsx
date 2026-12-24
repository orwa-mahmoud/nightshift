import type { Proposal } from "@contracts/board";
import { NAMESPACES } from "@core/constants";
import { Button, Stack, Text, Textarea, TextInput } from "@mantine/core";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { BoardProblem } from "./BoardProblem";
import type { BoardChanger } from "./use-board";
import { usePendingCall } from "@shared/hooks/use-pending-call";
import { useHeldWords } from "@shared/ui/held-words";

/** Several picked proposals of one kind made into one new one; the originals are set aside. What is typed stays while the picks change. */
export const CombineForm = ({ picked, change, onDone }: Readonly<{ picked: readonly Proposal[]; change: BoardChanger; onDone: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const [title, setTitle] = useState("");
  const [text, setText] = useState("");
  useHeldWords(title.trim() !== "" || text.trim() !== "");
  const call = usePendingCall("board.combine");
  const isMixed = new Set(picked.map((proposal) => proposal.scope)).size > 1;
  const ready = !isMixed && title.trim() !== "" && text.trim() !== "";
  if (picked.length < 2) return <Text size="xs" c="dimmed" role="status">{t("board.combine.another")}</Text>;
  const combine = () => { void call.run(() => change({ op: "combine", ids: picked.map((proposal) => proposal.id), title: title.trim(), text })).then((done) => { if (done) onDone(); }); };
  return (
    <form onSubmit={(event) => { event.preventDefault(); if (ready) combine(); }}>
      <Stack gap="xs" data-testid="board-combine">
        <Text size="xs" c="dimmed">{t("board.combine.hint", { count: picked.length })}</Text>
        {isMixed && <Text size="xs" c="orange" role="status">{t("board.combine.mixed")}</Text>}
        <TextInput label={t("board.combine.title")} value={title} onChange={(event) => { setTitle(event.currentTarget.value); }} readOnly={call.pending} required dir="auto" />
        <Textarea label={t("board.combine.text")} value={text} onChange={(event) => { setText(event.currentTarget.value); }} readOnly={call.pending} autosize minRows={3} required dir="auto" />
        <Button type="submit" size="xs" style={{ alignSelf: "flex-start" }} disabled={!ready} loading={call.pending}>
          {t("board.combine.go")}
        </Button>
        <BoardProblem error={call.error} />
      </Stack>
    </form>
  );
};
