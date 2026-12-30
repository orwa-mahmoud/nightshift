import type { ItemField } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Select, Stack, TextInput } from "@mantine/core";
import { isRecord } from "@shared/catalog/arguments";
import { useActionClick } from "@shared/catalog/use-action-click";
import { ChangedSince } from "@shared/ui/ChangedSince";
import { Dialog } from "@shared/ui/Dialog";
import { StateView } from "@shared/ui/StateView";
import { useUnsaved } from "@shared/ui/use-unsaved";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { budgetProblem, changesTo, draftOf, type EditableItem, isSet, type ItemDraft, type ItemPart, keptMine, sameDraft, SIDE_PARTS, type SidePart } from "./draft";
import { AddParts } from "./ItemLine";
import { itemLabel } from "./item-title";
import { PART_ICONS } from "./part-looks";
import { PartFields } from "./PartFields";
import { usePartWords } from "./use-part-words";

/** The id of the item an edit's result names; null for one that names none. */
const idIn = (result: unknown): string | null => (isRecord(result) && isRecord(result.changed) && typeof result.changed.id === "string" ? result.changed.id : null);

/** The parts the whole form opens with: those the template in use lists, in its order, then any other the item already holds. */
const openedWith = (template: readonly ItemField[], held: ItemDraft): readonly SidePart[] => [...template, ...SIDE_PARTS.filter((part) => !template.includes(part as ItemField) && isSet(held, part))];

/** The list an item is written in: the catalog actions that write it, and the arguments that name it. */
export interface ItemList {
  readonly add: string;
  readonly change: string;
  readonly on: Readonly<Record<string, unknown>> & { readonly projectId: string };
}

/**
 * Writes an item of a list, or a new one. With `only`, the one part it names; otherwise its title,
 * what to build and the parts it has, with a button for each part it could still be given. An item
 * changed in an editor or by a session while the form is open shows both, and the person picks. One
 * that is taken out of the list meanwhile leaves its words to `onLost`, and a form given `words`
 * offers them as a new item.
 */
export const ItemEditor = ({ list, item, fields: template, only, words, before = [], window, onLost, onAdded, onClose }: Readonly<{
  list: ItemList;
  item: EditableItem | null;
  /** The parts the plan item template in use lists. */
  fields: readonly ItemField[];
  only?: ItemPart;
  /** What to start a new item with. */
  words?: ItemDraft;
  /** For a new item: those it can stand before. */
  before?: readonly Pick<EditableItem, "number" | "title">[];
  /** The title of the window it is written in; left out, it is written where it stands. */
  window?: string;
  onLost?: ((words: ItemDraft) => void) | undefined;
  /** For a new item: goes on to who works on it once it is in the list. */
  onAdded?: (id: string) => void;
  onClose: () => void;
}>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const { projectId } = list.on;
  const partWords = usePartWords(projectId);
  /** The item a new one stands before, by its place; null for last. */
  const [place, setPlace] = useState<string | null>(null);
  const now = draftOf(item);
  /** What the form started from: the item as it was read, and at which revision. */
  const [from, setFrom] = useState({ revision: item?.revision ?? "", draft: now });
  const [draft, setDraft] = useState(words ?? from.draft);
  const [opened, setOpened] = useState<readonly SidePart[]>(() => openedWith(template, words ?? from.draft));
  /** The part whose button was pressed last, which takes the focus. */
  const [asked, setAsked] = useState<SidePart | null>(null);
  /** What is typed and neither saved nor let go, handed on when the form goes with its item. */
  const unsaved = useRef<ItemDraft | null>(null);
  const lose = useRef(onLost);
  const goesOn = useRef(false);
  const { setTyped, done, close, question } = useUnsaved(() => {
    unsaved.current = null;
    onClose();
  });
  const saving = useActionClick(item === null ? list.add : list.change, (result) => {
    const id = goesOn.current ? idIn(result) : null;
    if (id !== null) onAdded?.(id);
    done();
  });
  const isTyped = !sameDraft(from.draft, draft);
  useEffect(() => { setTyped(isTyped); }, [setTyped, isTyped]);
  useEffect(() => {
    unsaved.current = isTyped ? draft : null;
    lose.current = onLost;
  });
  useEffect(() => () => { if (unsaved.current !== null) lose.current?.(unsaved.current); }, []);
  const changedSince = item !== null && !saving.pending && item.revision !== from.revision;
  const change = (next: Partial<ItemDraft>) => { setDraft((before) => ({ ...before, ...next })); };
  const save = () => {
    if (item === null) saving.send({ ...list.on, ...changesTo(draftOf(null), draft), ...(place === null ? {} : { place: Number(place) }) });
    else saving.send({ ...list.on, item: item.id ?? item.number, ...changesTo(now, draft), ...(item.id === null ? {} : { revision: item.revision }) });
  };
  const shown: readonly ItemPart[] = only === undefined ? ["what", ...opened] : [only];
  const unreadBudget = item !== null && item.limits !== null && "unread" in item.limits ? item.limits.unread.words : null;
  const canSave = !changedSince && draft.title.trim() !== "" && budgetProblem(draft.budget) === null;
  const says = (said: ItemDraft): string => [said.title, said.what, ...SIDE_PARTS.filter((part) => isSet(said, part)).map((part) => [t(`edit.${part}`), partWords(said, part)].join(": "))].filter((line) => line !== "").join("\n\n");
  const form = (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        save();
      }}
    >
      <Stack gap="sm" data-testid="plan-item-editor">
        {changedSince && (
          <ChangedSince
            now={says(now)}
            onTheirs={() => {
              setFrom({ revision: item.revision, draft: now });
              setDraft(now);
            }}
            onMine={() => {
              setFrom({ revision: item.revision, draft: now });
              setDraft((mine) => keptMine(from.draft, mine, now));
            }}
          />
        )}
        {only === undefined && <TextInput label={t("edit.title")} value={draft.title} onChange={(event) => { change({ title: event.currentTarget.value }); }} readOnly={saving.pending} required dir="auto" autoFocus />}
        {shown.map((part) => (
          <PartFields key={`${part}-${from.revision}`} projectId={projectId} part={part} draft={draft} unreadBudget={unreadBudget} disabled={saving.pending} autoFocus={part === (only ?? asked)} named={only !== undefined} onChange={change} />
        ))}
        {only === undefined && (
          <AddParts
            parts={SIDE_PARTS.filter((part) => !opened.includes(part)).map((part) => ({
              part,
              icon: PART_ICONS[part],
              label: t(`edit.${part}`),
              onAdd: () => {
                setOpened((before) => [...before, part]);
                setAsked(part);
              },
            }))}
          />
        )}
        {item === null && before.length > 0 && (
          <Select
            label={t("item.place.label")}
            placeholder={t("item.place.last")}
            data={before.map((each) => ({ value: String(each.number), label: t("item.place.before", { title: itemLabel(each) }) }))}
            value={place}
            onChange={setPlace}
            disabled={saving.pending}
            clearable
          />
        )}
        {saving.problem !== null && !changedSince && <StateView state={{ kind: "failed", message: saving.problem }} />}
        <Group justify="flex-end" gap="xs">
          <Button size="xs" variant="default" disabled={saving.pending} onClick={close}>
            {tCommon("actions.cancel")}
          </Button>
          {onAdded !== undefined && (
            <Button size="xs" variant="light" loading={saving.pending && goesOn.current} disabled={!canSave || saving.pending} onClick={() => { goesOn.current = true; save(); }}>
              {t("item.addAndAssign")}
            </Button>
          )}
          <Button size="xs" type="submit" loading={saving.pending && !goesOn.current} disabled={!canSave || saving.pending} onClick={() => { goesOn.current = false; }}>
            {item === null ? t("edit.add") : tCommon("actions.save")}
          </Button>
        </Group>
      </Stack>
      {question}
    </form>
  );
  return window === undefined ? form : <Dialog opened onClose={close} title={window} size="lg">{form}</Dialog>;
};
