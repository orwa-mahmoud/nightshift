import { MODEL_ROLES } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { fitsMark } from "@core/text-mark";
import { ActionIcon, Button, Fieldset, Group, SimpleGrid, Stack, Text, Textarea, TextInput } from "@mantine/core";
import { AgentSelect, EffortSelect, ModelSelect } from "@shared/agents/SeatFields";
import { type SeatParts, useSeatOffer } from "@shared/agents/use-seat-offer";
import { useWhileShown } from "@shared/hooks/use-while-shown";
import { DialogFooter } from "@shared/ui/DialogFooter";
import { IconPlus, IconTrash } from "@tabler/icons-react";
import { type ReactNode, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { CharacterSkills } from "./CharacterSkills";
import type { CharacterDraft, SeatRow } from "./draft";

const NO_SEAT: SeatParts = { host: "", model: "", effort: "" };

/** One preferred seat: an agent the app knows, one of its models and an effort that model takes. */
const PreferredSeat = ({ row, number, missing, onChange, onRemove }: Readonly<{ row: SeatRow; number: number; missing: boolean; onChange: (seat: SeatParts) => void; onRemove: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.characters);
  const offer = useSeatOffer(row.seat, { use: "chat", role: MODEL_ROLES.chat });
  const place = { number: String(number) };
  return (
    <Fieldset p="xs" data-testid="character-seat">
      <Stack gap={4}>
        <Group justify="space-between" wrap="nowrap">
          <Text size="sm" fw={500}>
            {t("fields.seatOf", place)}
          </Text>
          <ActionIcon variant="subtle" color="red" aria-label={t("fields.removeSeat", place)} onClick={onRemove}>
            <IconTrash size={16} />
          </ActionIcon>
        </Group>
        <SimpleGrid cols={{ base: 1, sm: 3 }} spacing="xs">
          <AgentSelect label={t("fields.agent")} aria-label={t("fields.agentOf", place)} offer={offer} onChange={onChange} empty={t("fields.agentHint")} cannot={t("fields.agentCannot", { agent: offer.title })} />
          <ModelSelect label={t("fields.model")} aria-label={t("fields.modelOf", place)} offer={offer} onChange={onChange} />
          <EffortSelect label={t("fields.effort")} aria-label={t("fields.effortOf", place)} offer={offer} onChange={onChange} />
        </SimpleGrid>
        {missing && (
          <Text size="xs" c="red" role="alert">
            {t("fields.seatNeeded")}
          </Text>
        )}
      </Stack>
    </Fieldset>
  );
};

/** Every field of a character, for a new one or a change; saving sends what the caller makes of the draft. */
export const CharacterForm = ({ initial, creating, busy, problem, onTyped, onSave, onSaved, onCancel }: Readonly<{
  initial: CharacterDraft;
  creating: boolean;
  busy: boolean;
  /** Why the last save did not go through, above the buttons. */
  problem: ReactNode;
  /** Told whether the form holds anything not saved. */
  onTyped: (typed: boolean) => void;
  /** Saves the draft, and says whether it was. */
  onSave: (draft: CharacterDraft) => Promise<boolean>;
  /** Told that the draft is saved while its form is still shown. */
  onSaved: () => void;
  onCancel: () => void;
}>) => {
  const { t } = useTranslation(NAMESPACES.characters);
  const [draft, setDraft] = useState(initial);
  const [nextKey, setNextKey] = useState(initial.seats.length);
  const [tried, setTried] = useState(false);
  const set = <K extends keyof CharacterDraft>(field: K, value: CharacterDraft[K]) => { setDraft((current) => ({ ...current, [field]: value })); };
  const isTyped = JSON.stringify(draft) !== JSON.stringify(initial);
  useEffect(() => { onTyped(isTyped); }, [onTyped, isTyped]);
  const nameNeeded = draft.name.trim() === "";
  const markLong = !fitsMark(draft.avatar) && draft.avatar !== initial.avatar;
  const isMissing = (row: SeatRow): boolean => row.seat.host === "";
  const finish = useWhileShown(onSaved);
  const save = () => {
    setTried(true);
    if (nameNeeded || markLong || draft.seats.some(isMissing)) return;
    void onSave(draft).then((saved) => { if (saved) finish(); });
  };
  return (
    <form onSubmit={(event) => { event.preventDefault(); save(); }} noValidate data-testid="character-form">
      <Stack gap="sm">
        <SimpleGrid cols={{ base: 1, sm: 2 }} spacing="xs">
          <TextInput
            label={t("fields.name")}
            value={draft.name}
            onChange={(event) => { set("name", event.currentTarget.value); }}
            readOnly={busy}
            error={tried && nameNeeded ? t("form.nameNeeded") : undefined}
            required
            dir="auto"
            data-autofocus
          />
          <TextInput
            label={t("fields.avatar")}
            description={t("fields.avatarHint")}
            inputWrapperOrder={["label", "input", "description", "error"]}
            value={draft.avatar}
            onChange={(event) => { set("avatar", event.currentTarget.value); }}
            readOnly={busy}
            error={markLong ? t("fields.avatarLong") : undefined}
          />
        </SimpleGrid>
        <Textarea
          label={t("fields.instructions")}
          description={t("fields.instructionsHint")}
          value={draft.instructions}
          onChange={(event) => { set("instructions", event.currentTarget.value); }}
          readOnly={busy}
          dir="auto"
          autosize
          minRows={6}
          maxRows={18}
        />
        <CharacterSkills skills={draft.skills} onChange={(change) => { setDraft((current) => ({ ...current, skills: change(current.skills) })); }} />
        <Stack gap={4}>
          <Text size="sm" fw={500}>
            {t("fields.seats")}
          </Text>
          <Text size="xs" c="dimmed">
            {t("fields.seatsHint")}
          </Text>
          {draft.seats.map((row, index) => (
            <PreferredSeat
              key={row.key}
              row={row}
              number={index + 1}
              missing={tried && isMissing(row)}
              onChange={(seat) => { set("seats", draft.seats.map((candidate) => (candidate.key === row.key ? { ...candidate, seat } : candidate))); }}
              onRemove={() => { set("seats", draft.seats.filter((candidate) => candidate.key !== row.key)); }}
            />
          ))}
          <Button
            size="xs"
            variant="subtle"
            leftSection={<IconPlus size={14} />}
            style={{ alignSelf: "flex-start" }}
            onClick={() => {
              set("seats", [...draft.seats, { key: nextKey, seat: NO_SEAT }]);
              setNextKey(nextKey + 1);
            }}
          >
            {t("fields.addSeat")}
          </Button>
        </Stack>
        <DialogFooter note={problem}>
          <Button variant="default" onClick={onCancel} disabled={busy}>
            {t("form.cancel")}
          </Button>
          <Button type="submit" loading={busy}>
            {creating ? t("form.create") : t("form.save")}
          </Button>
        </DialogFooter>
      </Stack>
    </form>
  );
};
