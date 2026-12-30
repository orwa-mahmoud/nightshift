import type { CatalogEntry } from "@contracts/catalogs";
import { NAMESPACES } from "@core/constants";
import { Input, Select, Stack, Textarea } from "@mantine/core";
import { CatalogPicks, useCatalogEntries } from "@shared/catalogs/CatalogPicks";
import { withSaved } from "@shared/ui/choices";
import { useTranslation } from "react-i18next";
import { BudgetFields } from "./BudgetFields";
import type { ItemDraft, ItemPart } from "./draft";
import { EVIDENCE_CATALOG, RECEIPTS_CATALOG } from "./use-part-words";

type Words = Extract<ItemPart, "what" | "verify" | "touches" | "commit">;
const ROWS: Readonly<Record<Words, number>> = { what: 4, verify: 2, touches: 1, commit: 1 };

/** What an evidence kind is for: what it says of itself, or when to use it. */
const aboutKind = (entry: CatalogEntry): string => (entry.description === "" ? entry.when : entry.description);

interface Props {
  readonly projectId: string;
  readonly part: ItemPart;
  readonly draft: ItemDraft;
  /** The words of a budget line nobody can read. */
  readonly unreadBudget: string | null;
  readonly disabled: boolean;
  readonly autoFocus: boolean;
  /** Stands under its own name already, so only who hears the field is told it. */
  readonly named: boolean;
  readonly onChange: (change: Partial<ItemDraft>) => void;
}

/** A field's name above it, or for who hears it where the name stands there already. */
const nameOf = (name: string, named: boolean) => (named ? { "aria-label": name } : { label: name });

/** The receipt an item is written up with, from the project's catalog. */
const ReceiptField = ({ projectId, draft, disabled, autoFocus, named, onChange }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { entries, titleOf } = useCatalogEntries(projectId, RECEIPTS_CATALOG);
  const offered = entries.filter((entry) => entry.hiddenFor.length === 0).map((entry) => ({ value: entry.key, label: entry.title }));
  return (
    <Select
      {...nameOf(t("edit.receipt"), named)}
      description={t("edit.hints.receipt")}
      placeholder={t("item.receiptInUse")}
      data={withSaved(offered, [draft.receipt], titleOf)}
      value={draft.receipt === "" ? null : draft.receipt}
      onChange={(receipt) => { onChange({ receipt: receipt ?? "" }); }}
      clearable
      searchable
      disabled={disabled}
      autoFocus={autoFocus}
    />
  );
};

/** What shows the work: kinds from the catalog, words of one's own, or both. */
const EvidenceFields = ({ projectId, draft, disabled, autoFocus, onChange }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { evidence } = draft;
  return (
    <Stack gap="xs">
      <CatalogPicks projectId={projectId} catalog={EVIDENCE_CATALOG} label={t("item.evidence.kinds")} placeholder={t("item.evidence.pick")} unread={t("item.evidence.unread")} picked={evidence.kinds} aboutOf={aboutKind} disabled={disabled} onPicked={(kinds) => { onChange({ evidence: { ...evidence, kinds } }); }} />
      <Textarea label={t("item.evidence.words")} description={t("edit.hints.evidence")} value={evidence.words} onChange={(event) => { onChange({ evidence: { ...evidence, words: event.currentTarget.value } }); }} readOnly={disabled} autosize minRows={1} maxRows={14} dir="auto" autoFocus={autoFocus} />
    </Stack>
  );
};

/** The fields that write one part of an item. */
export const PartFields = (props: Readonly<Props>) => {
  const { part, draft, unreadBudget, disabled, autoFocus, named, onChange } = props;
  const { t } = useTranslation(NAMESPACES.plans);
  if (part === "evidence") return <EvidenceFields {...props} />;
  if (part === "receipt") return <ReceiptField {...props} />;
  if (part === "budget") {
    return (
      <Input.Wrapper label={named ? undefined : t("edit.budget")} description={t("edit.hints.budget")} labelElement="div">
        <BudgetFields value={draft.budget} unread={unreadBudget} disabled={disabled} autoFocus={autoFocus} onChange={(budget) => { onChange({ budget }); }} />
      </Input.Wrapper>
    );
  }
  return (
    <Textarea
      {...nameOf(t(`edit.${part}`), named)}
      description={t(`edit.hints.${part}`)}
      value={draft[part]}
      onChange={(event) => { onChange({ [part]: event.currentTarget.value }); }}
      readOnly={disabled}
      autosize
      minRows={ROWS[part]}
      maxRows={14}
      dir="auto"
      autoFocus={autoFocus}
    />
  );
};
