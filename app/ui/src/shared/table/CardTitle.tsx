import { Text, type TextProps, UnstyledButton } from "@mantine/core";
import { createContext, type ReactNode, useContext } from "react";
import classes from "./catalog-table.module.css";

/** What opening the card being drawn does; null when its list opens nothing. */
const CardOpen = createContext<(() => void) | null>(null);

/**
 * A card of a list that opens its row. Its title is the card's button and stretches over the whole
 * card, so a press anywhere on it opens the row and the keyboard reaches it as one Tab stop; the
 * card's own controls sit above it and keep their own behaviour.
 */
export const OpenableCard = ({ onOpen, children }: Readonly<{ onOpen: (() => void) | undefined; children: ReactNode }>) => (
  <CardOpen.Provider value={onOpen ?? null}>
    <div className={classes.cardBody} data-opens={onOpen !== undefined}>
      {children}
    </div>
  </CardOpen.Provider>
);

/**
 * A card's title. In a list whose cards open, it is the card's button; `opens` false keeps it plain
 * for a card that cannot open, such as a project that is not set up.
 */
export const CardTitle = ({ opens = true, children, ...text }: Readonly<TextProps & { opens?: boolean; children: ReactNode }>) => {
  const open = useContext(CardOpen);
  // A title is often in another language than the app, so its words run their own way.
  const words = <bdi>{children}</bdi>;
  if (open === null || !opens) return <Text {...text}>{words}</Text>;
  return (
    <UnstyledButton
      className={classes.cardTitle}
      onClick={(event) => {
        // The list's own row press would open the row a second time.
        event.stopPropagation();
        open();
      }}
    >
      {/* The button is the block; the text keeps its own display, so a line clamp it asks for holds. */}
      <Text component="span" {...text}>
        {words}
      </Text>
    </UnstyledButton>
  );
};
