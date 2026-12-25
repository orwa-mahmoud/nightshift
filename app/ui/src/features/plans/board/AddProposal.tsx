import { type ProposalScope, PROPOSAL_SCOPES } from "@contracts/board";
import { NAMESPACES } from "@core/constants";
import { Button, Select, SimpleGrid, Stack, Textarea, TextInput } from "@mantine/core";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { oneOf } from "../council/requests";
import { BoardProblem } from "./BoardProblem";
import { withEditBlock, writtenAsEdits } from "./requests";
import { partName, type PlanParts } from "./target";
import type { BoardChanger } from "./use-board";
import { usePendingCall } from "@shared/hooks/use-pending-call";
import { useHeldWords } from "@shared/ui/held-words";

const SCOPES: readonly ProposalScope[] = Object.values(PROPOSAL_SCOPES);

/** A new proposal: one idea, a section of the plan, or the whole plan, kept apart from the plan until it is accepted. */
export const AddProposal = ({ parts, change }: Readonly<{ /** What the plan has to be about; null until it is read. */ parts: PlanParts | null; change: BoardChanger }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const [title, setTitle] = useState("");
  const [text, setText] = useState("");
  useHeldWords(title.trim() !== "" || text.trim() !== "");
  const [scope, setScope] = useState<ProposalScope>(PROPOSAL_SCOPES.idea);
  const [picked, setPicked] = useState<string | null>(null);
  const call = usePendingCall("board.add");
  /** The part picked, while the plan still has it. */
  const target = picked !== null && parts !== null && partName(parts, picked) !== null ? picked : null;
  const isAboutPart = scope === PROPOSAL_SCOPES.section;
  const ready = title.trim() !== "" && text.trim() !== "" && (!isAboutPart || target !== null);
  const add = () => {
    void call
      .run(() => change({ op: "add", title: title.trim(), text, scope, ...(isAboutPart && target !== null ? { target } : {}) }))
      .then((done) => {
        if (!done) return;
        setTitle("");
        setText("");
        setPicked(null);
      });
  };
  return (
    <form onSubmit={(event) => { event.preventDefault(); if (ready) add(); }}>
      <Stack gap="xs" data-testid="board-add">
        <SimpleGrid cols={{ base: 1, sm: isAboutPart ? 3 : 2 }} spacing="xs" style={{ alignItems: "end" }}>
          <TextInput label={t("board.add.title")} value={title} onChange={(event) => { setTitle(event.currentTarget.value); }} readOnly={call.pending} required dir="auto" />
          <Select
            label={t("board.add.scope")}
            data={SCOPES.map((value) => ({ value, label: t(`board.scopes.${value}`) }))}
            value={scope}
            onChange={(value) => { setScope(oneOf(SCOPES, value) ?? PROPOSAL_SCOPES.idea); }}
            allowDeselect={false}
          />
          {isAboutPart && (
            <Select
              label={t("board.add.target")}
              placeholder={t("board.add.targetPick")}
              description={t("board.add.targetHint")}
              data={[{ group: t("contract"), items: parts?.headings ?? [] }, { group: t("items"), items: parts?.items ?? [] }].filter(({ items }) => items.length > 0)}
              nothingFoundMessage={t("board.add.noTarget")}
              value={target}
              onChange={setPicked}
              searchable
              allowDeselect={false}
              required
              dir="auto"
            />
          )}
        </SimpleGrid>
        <Textarea label={t("board.add.text")} description={t(`board.add.textHints.${scope}`)} value={text} onChange={(event) => { setText(event.currentTarget.value); }} readOnly={call.pending} autosize minRows={3} required dir="auto" />
        {writtenAsEdits(scope) && (
          <Button size="xs" variant="subtle" style={{ alignSelf: "flex-start" }} onClick={() => { setText(withEditBlock(text)); }}>
            {t("board.add.editBlock")}
          </Button>
        )}
        <Button type="submit" size="xs" style={{ alignSelf: "flex-start" }} disabled={!ready} loading={call.pending}>
          {t("board.add.go")}
        </Button>
        <BoardProblem error={call.error} />
      </Stack>
    </form>
  );
};
