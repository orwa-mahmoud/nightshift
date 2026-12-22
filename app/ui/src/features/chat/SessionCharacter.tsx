import type { ChangeSessionRequest, ChatSessionSummary } from "@contracts/chat";
import type { CharacterSeat } from "@contracts/characters";
import { CHARACTER_SCOPES } from "@contracts/characters";
import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Menu, Stack, Text } from "@mantine/core";
import { useAgentTitle } from "@shared/agents/use-agents";
import { useAction } from "@shared/catalog/context";
import { chooseCharacter, refreshCharacters } from "@shared/characters/api";
import { CharacterPicker, useCharacterLookup, usePlainView } from "@shared/characters/characters";
import { IN_POPOVER } from "@shared/ui/in-popover";
import { useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";

/**
 * The change that moves a conversation onto a character's preferred seat: to another agent, every
 * part of the seat; on the same agent, only the parts that differ.
 */
export const seatChangeOf = (session: Pick<ChatSessionSummary, "host" | "connection" | "model" | "effort">, seat: CharacterSeat): ChangeSessionRequest => {
  if (seat.host !== session.host) return { host: seat.host, connection: seat.connection, model: seat.model, effort: seat.effort };
  return {
    ...(seat.connection === session.connection ? {} : { connection: seat.connection }),
    ...(seat.model === session.model ? {} : { model: seat.model }),
    ...(seat.effort === session.effort ? {} : { effort: seat.effort }),
  };
};

const isEmpty = (change: ChangeSessionRequest): boolean => Object.keys(change).length === 0;

/**
 * The character a conversation acts as and where that was chosen, a picker to choose one for this
 * conversation alone and a reset, and the character's preferred seats as a separate, explicit
 * step: choosing a character never moves the conversation by itself. Nothing shows in plain view.
 */
export const SessionCharacter = ({ session, onSeat, onProblem }: Readonly<{
  session: ChatSessionSummary;
  /** Moves the conversation, through the same change its seat picker makes. */
  onSeat: (change: ChangeSessionRequest) => void;
  /** Shows a choice that did not go through where the conversation shows its problems. */
  onProblem: (cause: unknown) => void;
}>) => {
  const { t } = useTranslation(NAMESPACES.characters);
  const { t: tChat } = useTranslation(NAMESPACES.chat);
  const plain = usePlainView();
  const queryClient = useQueryClient();
  const title = useAgentTitle();
  const character = useCharacterLookup()(session.character.character);
  const seats = character?.preferredSeats ?? [];
  const choose = async (picked: string | null) => {
    refreshCharacters(queryClient, await chooseCharacter({ scope: CHARACTER_SCOPES.session, target: session.id, character: picked }));
  };
  const takeSeat = (seat: CharacterSeat) => {
    const change = seatChangeOf(session, seat);
    if (!isEmpty(change)) onSeat(change);
  };

  useAction(
    () => ({
      descriptor: {
        key: "chat.character",
        kind: ACTION_KINDS.write,
        description: "Choose the character the open conversation acts as, for this conversation alone; null clears it so the project's or the person's choice applies. It never moves the conversation to another agent or model.",
        arguments: { type: "object", properties: { character: { type: "string", description: "The character's id; empty clears this conversation's choice." } }, required: ["character"], additionalProperties: false },
      },
      run: async (args) => {
        const picked = typeof args.character === "string" && args.character !== "" ? args.character : null;
        await choose(picked);
        return { character: picked };
      },
    }),
    [session.id],
  );

  useAction(
    () => ({
      descriptor: {
        key: "chat.character.seat",
        kind: ACTION_KINDS.write,
        description: "Move the open conversation onto one of its character's preferred seats, counted from 0. This is the only way a character's seat reaches a conversation.",
        arguments: { type: "object", properties: { seat: { type: "number", minimum: 0, description: "Which of the character's preferred seats." } }, required: ["seat"], additionalProperties: false },
      },
      isAvailable: () => seats.length > 0,
      run: (args) => {
        const seat = seats[Number(args.seat)];
        if (seat === undefined) throw new Error(`the character has ${String(seats.length)} preferred seats; seat ${String(args.seat)} is not one of them`);
        const change = seatChangeOf(session, seat);
        if (!isEmpty(change)) onSeat(change);
        return change;
      },
    }),
    [session.id, session.host, session.connection, session.model, session.effort, JSON.stringify(seats)],
  );

  if (plain) return null;
  const name = { name: character?.name ?? "" };
  const only = seats.length === 1 ? seats[0] : undefined;
  const seatLabel = (seat: CharacterSeat) => [title(seat.host), seat.connection, seat.model, seat.effort].filter((part): part is string => part !== null && part !== "").join(" · ");
  return (
    <Stack gap={4} data-testid="chat-character">
      <Text size="xs" fw={500}>
        {tChat("character.label")}
      </Text>
      <Group gap="xs" wrap="wrap">
        <CharacterPicker
          effective={session.character}
          scope={CHARACTER_SCOPES.session}
          label={tChat("character.label")}
          place={tChat("character.place")}
          onChoose={(picked) => { choose(picked).catch(onProblem); }}
          inPopover
        />
        {only !== undefined && (
          <Button size="compact-xs" variant="light" aria-label={t("seat.useOf", name)} onClick={() => { takeSeat(only); }}>
            {t("seat.use")}
          </Button>
        )}
        {seats.length > 1 && (
          <Menu position="bottom-end" {...IN_POPOVER}>
            <Menu.Target>
              <Button size="compact-xs" variant="light" aria-label={t("seat.choose", name)}>
                {t("seat.use")}
              </Button>
            </Menu.Target>
            <Menu.Dropdown>
              {seats.map((seat) => (
                <Menu.Item key={JSON.stringify(seat)} onClick={() => { takeSeat(seat); }}>
                  {seatLabel(seat)}
                </Menu.Item>
              ))}
            </Menu.Dropdown>
          </Menu>
        )}
      </Group>
    </Stack>
  );
};
