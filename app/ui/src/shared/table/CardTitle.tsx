import { Text, type TextProps, UnstyledButton } from "@mantine/core";
import { createContext, type MouseEvent, type ReactNode, useContext } from "react";
import classes from "./catalog-table.module.css";

/** What opening the card being drawn does; null when its list opens nothing. */
const CardOpen = createContext<(() => void) | null>(null);

/** Where a press inside a card belongs to a control of its own, which keeps its own behaviour. */
const CONTROLS = "button, a, input, select, textarea, label, [role='button'], [role='checkbox'], [role='menuitem']";

/** True when a click started on one of the card's own controls rather than on the card. */
const fromControl = (event: MouseEvent<HTMLElement>): boolean => event.target instanceof Element && event.target.closest(CONTROLS) !== null;

/**
 * A card of a list that opens its row. A click anywhere on the card opens it, and its title is the
 * button the keyboard reaches, so every card is a Tab stop of its own beside the controls it holds.
 */
export const OpenableCard = ({ onOpen, children }: Readonly<{ onOpen: (() => void) | undefined; children: ReactNode }>) => (
  <CardOpen.Provider value={onOpen ?? null}>
    <div
      className={classes.cardBody}
      data-opens={onOpen !== undefined}
      onClick={(event) => {
        if (onOpen === undefined || fromControl(event)) return;
        // The list's own row press would open the row a second time.
        event.stopPropagation();
        onOpen();
      }}
    >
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
  if (open === null || !opens) return <Text {...text}>{children}</Text>;
  return (
    <UnstyledButton className={classes.cardTitle} onClick={open}>
      {/* The button is the block; the text keeps its own display, so a line clamp it asks for holds. */}
      <Text component="span" {...text}>
        {children}
      </Text>
    </UnstyledButton>
  );
};
