import type { ProposalStage } from "@contracts/board";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Badge, Button, Group, Select, Stack, Text, useDirection } from "@mantine/core";
import { IconArrowLeft, IconArrowRight, IconX } from "@tabler/icons-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { oneOf } from "../council/requests";
import { STAGES } from "./requests";

/**
 * A workflow's stages in order, each moved, taken out or added again as often as wanted. A
 * proposal's own workflow can also go back to following the board's. No stage gates another.
 */
export const WorkflowEditor = ({ stages, name, follows, onChange, onFollow }: Readonly<{
  /** The stages in force: the proposal's own, or the board's it follows. */
  stages: readonly ProposalStage[];
  /** What the editor's controls are named by, such as "the board" or a proposal's title. */
  name: string;
  /** For a proposal: whether it follows the board's stages now. */
  follows?: boolean;
  onChange: (stages: ProposalStage[]) => void;
  /** For a proposal: follow the board's stages again. */
  onFollow?: () => void;
}>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { dir } = useDirection();
  const [Earlier, Later] = dir === "rtl" ? [IconArrowRight, IconArrowLeft] : [IconArrowLeft, IconArrowRight];
  const [adding, setAdding] = useState<ProposalStage | null>(null);
  const place = { name };
  const swap = (index: number, other: number) => {
    const next = [...stages];
    const [a, b] = [next[index], next[other]];
    if (a === undefined || b === undefined) return;
    next[index] = b;
    next[other] = a;
    onChange(next);
  };
  return (
    <Stack gap={6} data-testid="board-workflow" data-for={name}>
      {follows === true && <Text size="xs" c="dimmed">{t("board.workflow.follows")}</Text>}
      {stages.length === 0 ? (
        <Text size="xs" c="dimmed">{t("board.workflow.none")}</Text>
      ) : (
        <Group gap={4} wrap="wrap" aria-label={t("board.workflow.stagesOf", place)} role="list">
          {stages.map((stage, index) => {
            const at = { stage: t(`board.stages.${stage}`), index: index + 1, ...place };
            return (
              <Group key={`${String(index)}-${stage}`} gap={2} wrap="nowrap" role="listitem" data-stage={stage}>
                <ActionIcon size="xs" variant="subtle" color="gray" disabled={index === 0} aria-label={t("board.workflow.earlier", at)} onClick={() => { swap(index, index - 1); }}>
                  <Earlier size={12} />
                </ActionIcon>
                <Badge variant="light">{t(`board.stages.${stage}`)}</Badge>
                <ActionIcon size="xs" variant="subtle" color="gray" disabled={index === stages.length - 1} aria-label={t("board.workflow.later", at)} onClick={() => { swap(index, index + 1); }}>
                  <Later size={12} />
                </ActionIcon>
                <ActionIcon size="xs" variant="subtle" color="red" aria-label={t("board.workflow.remove", at)} onClick={() => { onChange(stages.filter((_, other) => other !== index)); }}>
                  <IconX size={12} />
                </ActionIcon>
              </Group>
            );
          })}
        </Group>
      )}
      <Group gap="xs" align="flex-end">
        <Select
          size="xs"
          label={t("board.workflow.add")}
          aria-label={t("board.workflow.addTo", place)}
          data={STAGES.map((stage) => ({ value: stage, label: t(`board.stages.${stage}`) }))}
          value={adding}
          onChange={(value) => { setAdding(oneOf(STAGES, value)); }}
          placeholder={t("board.workflow.pick")}
          allowDeselect={false}
          style={{ minInlineSize: 140 }}
        />
        <Button size="xs" variant="light" disabled={adding === null} onClick={() => { if (adding !== null) { onChange([...stages, adding]); setAdding(null); } }}>
          {t("board.workflow.addStage")}
        </Button>
        {onFollow !== undefined && follows !== true && (
          <Button size="xs" variant="subtle" onClick={onFollow}>
            {t("board.workflow.followBoard")}
          </Button>
        )}
      </Group>
    </Stack>
  );
};
