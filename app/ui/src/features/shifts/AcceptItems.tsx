import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import type { FindingKind, ReviewResponse, ShiftDetail, ShiftFinding } from "@contracts/shifts";
import { FINDING_KINDS, ITEM_STATES, REVIEW_STANDINGS, SHIFT_PATHS } from "@contracts/shifts";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { toggled } from "@core/lists";
import { Button, Checkbox, Stack, Text } from "@mantine/core";
import { sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { PERSON_CLICK } from "@shared/delegation/api";
import { enumOf, textListArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useClick } from "@shared/catalog/use-click";
import { plainWords } from "@shared/markdown/parse";
import { ChooseAll } from "@shared/ui/ChooseAll";
import { Dialog } from "@shared/ui/Dialog";
import { DialogFooter } from "@shared/ui/DialogFooter";
import { StateView } from "@shared/ui/StateView";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { groupOf, whyKey } from "./findings";

const ACCEPT_KEY = "shift.accept-items";

/** A finished item that waits for the person's review. */
interface Waiting {
  readonly receiptId: string;
  readonly label: string;
  /** What its records say against taking it as it is: a check that failed, or what was not verified though a check was asked for; null when nothing does. */
  readonly doubt: ShiftFinding | null;
}

/** The finished items of `shift` that wait for review: the ones with a failed check first, then the ones not verified, then the rest. */
export const waitingItems = (shift: ShiftDetail): readonly Waiting[] => {
  const all = shift.reviews.flatMap((review): Waiting[] => {
    const item = shift.items.find((candidate) => candidate.id === review.itemId);
    if (review.standing !== REVIEW_STANDINGS.waiting || item?.state !== ITEM_STATES.ticked) return [];
    const found = (kind: FindingKind) => shift.review.findings.find((finding) => finding.itemId === item.id && groupOf(shift, finding) === kind);
    return [{ receiptId: review.receiptId, label: `${String(item.number)}. ${plainWords(item.title)}`, doubt: found(FINDING_KINDS.failed) ?? found(FINDING_KINDS.unverified) ?? null }];
  });
  const rank = ({ doubt }: Waiting) => {
    if (doubt === null) return 2;
    return doubt.kind === FINDING_KINDS.failed ? 0 : 1;
  };
  return all.toSorted((left, right) => rank(left) - rank(right));
};

/** The finished items to accept, the doubtful ones named first with why. Those there as it opens are chosen; one that finishes meanwhile is not until the person has seen it and ticks it. */
const AcceptForm = ({ items, busy, error, onAccept }: Readonly<{ items: readonly Waiting[]; busy: boolean; error: string | null; onAccept: (receiptIds: readonly string[]) => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const [ticked, setTicked] = useState<readonly string[]>(() => items.map(({ receiptId }) => receiptId));
  const chosen = items.filter(({ receiptId }) => ticked.includes(receiptId));
  const groups = [
    { key: "doubtful", items: items.filter(({ doubt }) => doubt !== null) },
    { key: "clear", items: items.filter(({ doubt }) => doubt === null) },
  ] as const;
  return (
    <Stack gap="md" data-testid="accept-items">
      <ChooseAll all={items.map(({ receiptId }) => receiptId)} chosen={ticked} onChange={setTicked} />
      {groups.map((group) => group.items.length === 0 ? null : (
        <Stack key={group.key} gap="xs" data-group={group.key}>
          <Text size="sm" fw={600}>{t(`acceptItems.${group.key}`)}</Text>
          {group.items.map(({ receiptId, label, doubt }) => (
            <Checkbox
              key={receiptId}
              label={<bdi>{label}</bdi>}
              description={doubt === null ? undefined : <>{t(whyKey(doubt.kind, doubt.note))} {doubt.note !== null && <bdi>{plainWords(doubt.note)}</bdi>}</>}
              checked={ticked.includes(receiptId)}
              onChange={(event) => { setTicked(toggled(ticked, receiptId, event.currentTarget.checked)); }}
            />
          ))}
        </Stack>
      ))}
      <DialogFooter note={error !== null && <StateView state={{ kind: "failed", message: error }} />}>
        <Button loading={busy} disabled={chosen.length === 0} onClick={() => { onAccept(chosen.map(({ receiptId }) => receiptId)); }}>
          {t("acceptItems.confirm", { number: chosen.length })}
        </Button>
      </DialogFooter>
    </Stack>
  );
};

/** Accepting the shift's finished items together, from its review. Nothing when none waits, or the shift is archived. */
export const AcceptItems = ({ projectId, shift }: Readonly<{ projectId: string; shift: ShiftDetail }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const queryClient = useQueryClient();
  const { click, busy, error } = useClick();
  const [opened, setOpened] = useState(false);
  const items = shift.archive === null ? waitingItems(shift) : [];
  const ids = items.map(({ receiptId }) => receiptId);
  useAction(
    () => ({
      descriptor: {
        key: ACCEPT_KEY,
        kind: ACTION_KINDS.write,
        description: "Accept finished items of the open shift that wait for the person's review. Only the person's own click accepts work.",
        on: { projectId, shiftId: shift.id },
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: { receiptIds: { type: "array", items: { type: "string", enum: enumOf(ids) }, minItems: 1, uniqueItems: true, description: "The receipts of the items to accept." } },
          required: ["receiptIds"],
          additionalProperties: false,
        },
      },
      personOnly: true,
      isAvailable: () => ids.length > 0,
      run: async (args) => {
        const wanted = textListArgument(args.receiptIds, "receiptIds");
        try {
          for (const receiptId of wanted) await sendJson<ReviewResponse>(fillPath(SHIFT_PATHS.receiptReview, { projectId, shiftId: shift.id, receiptId }), "POST", { action: "accept" }, undefined, PERSON_CLICK);
        } finally {
          // What was accepted before a refusal stays accepted.
          await queryClient.invalidateQueries({ queryKey: QUERY_KEYS.shift(projectId, shift.id) });
        }
        return { accepted: wanted.length };
      },
    }),
    [projectId, shift.id, ids.join("|"), queryClient],
  );
  if (items.length === 0 && !opened) return null;
  return (
    <>
      {items.length > 0 && (
        <Button size="compact-sm" onClick={() => { setOpened(true); }}>
          {t("acceptItems.label")}
        </Button>
      )}
      <Dialog opened={opened} onClose={() => { setOpened(false); }} title={t("acceptItems.title")} size="lg">
        <AcceptForm items={items} busy={busy !== null} error={error} onAccept={(receiptIds) => { void click(ACCEPT_KEY, { receiptIds }).then((ran) => { if (ran) setOpened(false); }); }} />
      </Dialog>
    </>
  );
};
