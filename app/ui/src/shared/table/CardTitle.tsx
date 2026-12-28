import { Paper, Text, type TextProps, UnstyledButton } from "@mantine/core";
import { createContext, type ReactNode, useContext } from "react";
import { classNames } from "@core/class-names";
import surfaces from "../ui/surfaces.module.css";
import classes from "./catalog-table.module.css";
import { isCopying, pressesCard } from "./row-press";

/** What opening the card being drawn does; null when its list opens nothing. */
const CardOpen = createContext<(() => void) | null>(null);

/**
 * A card of a list that opens its row. A press anywhere on it opens the row, and its title is the
 * button the keyboard reaches, as one Tab stop. The card's own controls keep their own behaviour,
 * and its words can be selected and copied.
 */
export const OpenableCard = ({ onOpen, children }: Readonly<{ onOpen: (() => void) | undefined; children: ReactNode }>) => (
  <CardOpen.Provider value={onOpen ?? null}>
    // The press on the surface repeats what the title's button does, so it is no control of its own.
    <div
      role="presentation"
      className={classes.cardBody}
      data-opens={onOpen !== undefined}
      onClick={(event) => { if (pressesCard(event.currentTarget, event.target)) onOpen?.(); }}
    >
      {children}
    </div>
  </CardOpen.Provider>
);

/** The cards of a list that is not a table, side by side as a table's are; `wide` for cards that carry sentences. */
export const CardGrid = ({ wide = false, children }: Readonly<{ wide?: boolean; children: ReactNode }>) => (
  <div className={classes.cardGrid} data-wide={wide}>{children}</div>
);

/** One card outside a table: the surface, the press and the focus ring a table's card has. */
export const ListCard = ({ onOpen, children, ...data }: Readonly<{ onOpen?: (() => void) | undefined; children: ReactNode } & Record<`data-${string}`, string>>) => (
  <Paper component="article" className={classNames(classes.card, onOpen === undefined ? undefined : surfaces.lift)} {...data}>
    <OpenableCard onOpen={onOpen}>{children}</OpenableCard>
  </Paper>
);

/**
 * A card's title. In a list whose cards open, it is the card's button; `opens` false keeps it plain
 * for a card that cannot open, such as a project that is not set up.
 */
export const CardTitle = ({ opens = true, children, ...text }: Readonly<TextProps & { opens?: boolean; children: ReactNode }>) => {
  const open = useContext(CardOpen);
  // A title is often in another language than the app, so its words run their own way and are cut at their own end.
  const own = { ...text, dir: "auto", className: classNames(surfaces.ownWords, text.className) } as const;
  if (open === null || !opens) return <Text {...own}>{children}</Text>;
  return (
    <UnstyledButton
      className={classes.cardTitle}
      onClick={(event) => {
        // The list's own row press would open the row a second time.
        event.stopPropagation();
        if (!isCopying()) open();
      }}
    >
      {/* The button is the block; the text keeps its own display, so a line clamp it asks for holds. */}
      <Text component="span" {...own}>
        {children}
      </Text>
    </UnstyledButton>
  );
};
