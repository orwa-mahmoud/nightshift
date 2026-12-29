import type { ItemField, PlanItem } from "@contracts/plans";
import { ITEM_FIELDS } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack, Textarea, TextInput } from "@mantine/core";
import { useActionClick } from "@shared/catalog/use-action-click";
import { StateView } from "@shared/ui/StateView";
import { useUnsaved } from "@shared/ui/use-unsaved";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { ChangedSince } from "@shared/ui/ChangedSince";
import { PLAN_ACTIONS } from "./action-keys";
import { plainTitle } from "./item-title";

/** The parts of an item in the form, in the order an item holds them. */
const ITEM_PARTS = ["what", ...ITEM_FIELDS] as const;
export type ItemPart = (typeof ITEM_PARTS)[number];

const FIELD_NAMES = ["title", ...ITEM_PARTS] as const;
export type ItemWords = Readonly<Record<(typeof FIELD_NAMES)[number], string>>;

/** An item as the form holds it: the number its title opens with stays the plan's, and is left out. */
const fieldsOf = (item: PlanItem | null): ItemWords => ({
  title: plainTitle(item?.title ?? ""),
  what: item?.what ?? "",
  verify: item?.verify ?? "",
  evidence: item?.evidence ?? "",
  commit: item?.commit ?? "",
  touches: item?.touches ?? "",
  budget: item?.budget ?? "",
});

const ROWS: Readonly<Record<ItemPart, number>> = { what: 4, verify: 2, evidence: 1, commit: 1, touches: 1, budget: 1 };

/**
 * The parts the form offers: what to build, then each part the plan item template in use lists, in
 * its order, then any other part the item already holds or a click asked to open. The files it touches
 * and its budget are always there, since they decide how the shift works and not what the item says.
 */
const ALWAYS: ReadonlySet<ItemField> = new Set(["touches", "budget"]);
const offered = (template: readonly ItemField[], held: ItemWords, focus: ItemPart | "title"): readonly ItemPart[] => [
  "what",
  ...template,
  ...ITEM_FIELDS.filter((part) => !template.includes(part) && (held[part] !== "" || focus === part || ALWAYS.has(part))),
];

/**
 * Writes an item of the plan, or a new one, by the parts the plan item template in use lists. An item changed in an editor or by a
 * session while the form is open shows both, and the person picks. One that is taken out of the plan
 * meanwhile leaves its words to `onLost`, and a form given `words` offers them as a new item.
 */
export const ItemEditor = ({ projectId, planKey, item, fields: template, focus = "title", words, onLost, onClose }: Readonly<{ projectId: string; planKey: string; item: PlanItem | null; /** The parts the plan item template in use lists. */ fields: readonly ItemField[]; focus?: ItemPart | "title"; /** What to start a new item with. */ words?: ItemWords; onLost?: ((words: ItemWords) => void) | undefined; onClose: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  /** What the form started from: the item as it was read, and at which revision. */
  const [from, setFrom] = useState({ revision: item?.revision ?? "", fields: fieldsOf(item) });
  const [fields, setFields] = useState(words ?? from.fields);
  /** What is typed and neither saved nor let go, handed on when the form goes with its item. */
  const unsaved = useRef<ItemWords | null>(null);
  const lose = useRef(onLost);
  const { setTyped, done, close, question } = useUnsaved(() => {
    unsaved.current = null;
    onClose();
  });
  const saving = useActionClick(item === null ? PLAN_ACTIONS.add : PLAN_ACTIONS.change, done);
  const isTyped = FIELD_NAMES.some((name) => fields[name] !== from.fields[name]);
  useEffect(() => { setTyped(isTyped); }, [setTyped, isTyped]);
  useEffect(() => {
    unsaved.current = isTyped ? fields : null;
    lose.current = onLost;
  });
  useEffect(() => () => { if (unsaved.current !== null) lose.current?.(unsaved.current); }, []);
  const now = fieldsOf(item);
  const parts = offered(template, words ?? from.fields, focus);
  const changedSince = item !== null && !saving.pending && item.revision !== from.revision;
  const set = (name: keyof ItemWords, value: string) => { setFields((before) => ({ ...before, [name]: value })); };
  const save = () => {
    if (item === null) {
      saving.send({ projectId, planKey, ...fields });
      return;
    }
    const changes = Object.fromEntries(FIELD_NAMES.filter((name) => fields[name] !== now[name]).map((name) => [name, fields[name]]));
    saving.send({ projectId, planKey, item: item.id ?? item.number, ...changes, ...(item.id === null ? {} : { revision: item.revision }) });
  };
  return (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        save();
      }}
    >
      <Stack gap="sm" data-testid="plan-item-editor">
        {changedSince && (
          <ChangedSince
            now={[now.title, ...ITEM_PARTS.filter((part) => now[part] !== "").map((part) => [t(`edit.${part}`), now[part]].join(": "))].join("\n\n")}
            onTheirs={() => {
              setFrom({ revision: item.revision, fields: now });
              setFields(now);
            }}
            onMine={() => {
              setFrom({ revision: item.revision, fields: now });
              // Only what the person wrote is theirs: a part they left alone takes what it says now.
              setFields((mine) => ({ ...mine, ...Object.fromEntries(FIELD_NAMES.filter((name) => mine[name] === from.fields[name]).map((name) => [name, now[name]])) }));
            }}
          />
        )}
        <TextInput label={t("edit.title")} value={fields.title} onChange={(event) => { set("title", event.currentTarget.value); }} readOnly={saving.pending} required dir="auto" autoFocus={focus === "title"} />
        {parts.map((part) => (
          <Textarea
            key={part}
            label={t(`edit.${part}`)}
            description={t(`edit.hints.${part}`)}
            value={fields[part]}
            onChange={(event) => { set(part, event.currentTarget.value); }}
            readOnly={saving.pending}
            autosize
            minRows={ROWS[part]}
            maxRows={14}
            dir="auto"
            autoFocus={focus === part}
          />
        ))}
        {saving.problem !== null && !changedSince && <StateView state={{ kind: "failed", message: saving.problem }} />}
        <Group justify="flex-end" gap="xs">
          <Button size="xs" variant="default" disabled={saving.pending} onClick={close}>
            {tCommon("actions.cancel")}
          </Button>
          <Button size="xs" type="submit" loading={saving.pending} disabled={changedSince || fields.title.trim() === ""}>
            {item === null ? t("edit.add") : tCommon("actions.save")}
          </Button>
        </Group>
      </Stack>
      {question}
    </form>
  );
};
