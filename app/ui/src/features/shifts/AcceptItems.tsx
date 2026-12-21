import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import type { ReviewResponse, ShiftDetail } from "@contracts/shifts";
import { FINDING_KINDS, ITEM_STATES, REVIEW_STANDINGS, SHIFT_PATHS } from "@contracts/shifts";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { toggled } from "@core/lists";
import { Button, Checkbox, Group, Stack, Text } from "@mantine/core";
import { sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { enumOf, textListArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useClick } from "@shared/catalog/use-click";
import { parseInline, plainText } from "@shared/markdown/parse";
import { Dialog } from "@shared/ui/Dialog";
import { StateView } from "@shared/ui/StateView";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";

const ACCEPT_KEY = "shift.accept-items";

/** A finished item that waits for the person's review. */
interface Waiting {
  readonly receiptId: string;
  readonly label: string;
  /** What its records say against taking it as it is: a check that failed, or what was not verified; null when nothing does. */
  readonly doubt: { readonly failed: boolean; readonly note: string | null } | null;
}

/** The finished items of `shift` that wait for review: the ones with a failed check first, then the ones not verified, then the rest. */
export const waitingItems = (shift: ShiftDetail): readonly Waiting[] => {
  const all = shift.reviews.flatMap((review): Waiting[] => {
    const item = shift.items.find((candidate) => candidate.id === review.itemId);
    if (review.standing !== REVIEW_STANDINGS.waiting || item?.state !== ITEM_STATES.ticked) return [];
    const found = (kind: string) => shift.review.findings.find((finding) => finding.itemId === item.id && finding.kind === kind);
    const failed = found(FINDING_KINDS.failed);
    const doubted = failed ?? found(FINDING_KINDS.unverified);
    return [{ receiptId: review.receiptId, label: `${String(item.number)}. ${plainText(parseInline(item.title))}`, doubt: doubted === undefined ? null : { failed: failed !== undefined, note: doubted.note } }];
  });
  const rank = ({ doubt }: Waiting) => {
    if (doubt === null) return 2;
    return doubt.failed ? 0 : 1;
  };
  return all.toSorted((left, right) => rank(left) - rank(right));
};

/** The words key of why an item is doubtful. */
const doubtKey = ({ failed, note }: NonNullable<Waiting["doubt"]>) => {
  if (failed) return "review.why.failed";
  return note === null ? "review.why.noReceipt" : "review.why.unverified";
};

/** The finished items to accept, all chosen to begin with, the doubtful ones named first with why. */
const AcceptForm = ({ items, busy, error, onAccept }: Readonly<{ items: readonly Waiting[]; busy: boolean; error: string | null; onAccept: (receiptIds: readonly string[]) => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const [left, setLeft] = useState<readonly string[]>([]);
  const chosen = items.filter(({ receiptId }) => !left.includes(receiptId));
  const groups = [
    { key: "doubtful", items: items.filter(({ doubt }) => doubt !== null) },
    { key: "clear", items: items.filter(({ doubt }) => doubt === null) },
  ] as const;
  return (
    <Stack gap="md" data-testid="accept-items">
      {groups.map((group) => group.items.length === 0 ? null : (
        <Stack key={group.key} gap="xs" data-group={group.key}>
          <Text size="sm" fw={600}>{t(`acceptItems.${group.key}`)}</Text>
          {group.items.map(({ receiptId, label, doubt }) => (
            <Checkbox
              key={receiptId}
              label={label}
              description={doubt === null ? undefined : [t(doubtKey(doubt)), doubt.note === null ? "" : plainText(parseInline(doubt.note))].join(" ").trim()}
              checked={!left.includes(receiptId)}
              onChange={(event) => { setLeft(toggled(left, receiptId, !event.currentTarget.checked)); }}
            />
          ))}
        </Stack>
      ))}
      {error !== null && <StateView state={{ kind: "failed", message: error }} />}
      <Group justify="flex-end">
        <Button loading={busy} disabled={chosen.length === 0} onClick={() => { onAccept(chosen.map(({ receiptId }) => receiptId)); }}>
          {t("acceptItems.confirm", { number: chosen.length })}
        </Button>
      </Group>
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
        personOnly: true,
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
      isAvailable: () => ids.length > 0,
      run: async (args) => {
        const wanted = textListArgument(args.receiptIds, "receiptIds");
        try {
          for (const receiptId of wanted) await sendJson<ReviewResponse>(fillPath(SHIFT_PATHS.receiptReview, { projectId, shiftId: shift.id, receiptId }), "POST", { action: "accept" });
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
