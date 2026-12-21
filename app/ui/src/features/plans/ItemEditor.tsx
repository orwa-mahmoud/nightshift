import type { ItemField, PlanItem } from "@contracts/plans";
import { ITEM_FIELDS } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack, Textarea, TextInput } from "@mantine/core";
import { useActionClick } from "@shared/catalog/use-action-click";
import { StateView } from "@shared/ui/StateView";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { ChangedSince } from "./ChangedSince";
import { PLAN_ACTIONS } from "./action-keys";

/** The parts of an item in the form, in the order an item holds them. */
export const ITEM_PARTS = ["what", ...ITEM_FIELDS] as const;
export type ItemPart = (typeof ITEM_PARTS)[number];

type Fields = Readonly<Record<ItemPart | "title", string>>;

/** The number a title opens with, which the plan keeps and the form leaves out. */
const NUMBER = /^\d+[.)]\s+/;

const fieldsOf = (item: PlanItem | null): Fields => ({
  title: (item?.title ?? "").replace(NUMBER, ""),
  what: item?.what ?? "",
  verify: item?.verify ?? "",
  evidence: item?.evidence ?? "",
  commit: item?.commit ?? "",
});

const ROWS: Readonly<Record<ItemPart, number>> = { what: 4, verify: 2, evidence: 1, commit: 1 };

/**
 * The parts the form offers: what to build, then each part the plan item template in use lists, in
 * its order, then any other part the item already holds or a click asked to open.
 */
const offered = (template: readonly ItemField[], held: Fields, focus: ItemPart | "title"): readonly ItemPart[] => [
  "what",
  ...template,
  ...ITEM_FIELDS.filter((part) => !template.includes(part) && (held[part] !== "" || focus === part)),
];

/**
 * Writes an item of the plan, or a new one, by the parts the plan item template in use lists. An item changed in an editor or by a
 * session while the form is open shows both, and the person picks.
 */
export const ItemEditor = ({ projectId, planKey, item, fields: template, focus = "title", onClose }: Readonly<{ projectId: string; planKey: string; item: PlanItem | null; /** The parts the plan item template in use lists. */ fields: readonly ItemField[]; focus?: ItemPart | "title"; onClose: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  /** What the form started from: the item as it was read, and at which revision. */
  const [from, setFrom] = useState({ revision: item?.revision ?? "", fields: fieldsOf(item) });
  const [fields, setFields] = useState(from.fields);
  const saving = useActionClick(item === null ? PLAN_ACTIONS.add : PLAN_ACTIONS.change, onClose);
  const now = fieldsOf(item);
  const parts = offered(template, from.fields, focus);
  const changedSince = item !== null && item.revision !== from.revision;
  const set = (name: keyof Fields, value: string) => { setFields((before) => ({ ...before, [name]: value })); };
  const save = () => {
    if (item === null) {
      saving.send({ projectId, planKey, ...fields });
      return;
    }
    const changes = Object.fromEntries(Object.entries(fields).filter(([name, value]) => value !== now[name as keyof Fields]));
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
            onMine={() => { setFrom({ revision: item.revision, fields: now }); }}
          />
        )}
        <TextInput label={t("edit.title")} value={fields.title} onChange={(event) => { set("title", event.currentTarget.value); }} required dir="auto" ref={focus === "title" ? (element) => { element?.focus(); } : undefined} />
        {parts.map((part) => (
          <Textarea
            key={part}
            label={t(`edit.${part}`)}
            description={t(`edit.hints.${part}`)}
            value={fields[part]}
            onChange={(event) => { set(part, event.currentTarget.value); }}
            autosize
            minRows={ROWS[part]}
            maxRows={14}
            dir="auto"
            autoFocus={focus === part}
          />
        ))}
        {saving.problem !== null && !changedSince && <StateView state={{ kind: "failed", message: saving.problem }} />}
        <Group justify="flex-end" gap="xs">
          <Button size="xs" variant="default" disabled={saving.pending} onClick={onClose}>
            {tCommon("actions.cancel")}
          </Button>
          <Button size="xs" type="submit" loading={saving.pending} disabled={changedSince || fields.title.trim() === ""}>
            {item === null ? t("edit.add") : tCommon("actions.save")}
          </Button>
        </Group>
      </Stack>
    </form>
  );
};
