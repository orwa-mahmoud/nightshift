import { type RefObject, useLayoutEffect, useRef } from "react";

/** The control that took the focus last. A control that leaves the page lets go of the focus, and this still knows it. */
let lastFocused: EventTarget | null = null;
document.addEventListener("focusin", (event) => { lastFocused = event.target; });

/** What has the focus now, or had it until the render that opened the surface took it off the page. */
const focused = (): HTMLElement | null => {
  const active = document.activeElement;
  if (active instanceof HTMLElement && active !== document.body) return active;
  return lastFocused instanceof HTMLElement && !lastFocused.isConnected ? lastFocused : null;
};

/** What a surface that opens now returns the focus to: the control that has it, or the button of the menu it was chosen from, since the menu goes. */
const openerNow = (): HTMLElement | null => {
  const from = focused();
  const button = from?.closest("[role=menu]")?.getAttribute("aria-labelledby");
  return (button == null ? null : document.getElementById(button)) ?? from;
};

/** What holds an entry of a page: the section, the dialog or the page it stands in. */
const HOLDERS = "section, [role=dialog], main";

/** Gives the focus to what held an entry that left the page, so the keyboard and a screen reader go on from there. */
const focusHolder = (holder: HTMLElement | null): void => {
  if (!holder?.isConnected) return;
  if (!holder.hasAttribute("tabindex")) holder.tabIndex = -1;
  holder.focus({ preventScroll: true });
};

/**
 * Gives the focus back to what held it when `opened` turned true, once it turns false again or the
 * surface leaves the page: the button that opened a panel, a dialog or a form in place. It returns
 * only when the closing left the focus with nothing, or where it was when the close began, so a close
 * that moved the focus on keeps it. The opener is kept for as long as `opened` stays true, so a surface
 * that swaps one container for another while open still returns to it. When the opener itself left the
 * page while open, `fallback` names the control that stands in its place once closed; with none, the
 * section that held the opener gets the focus.
 */
export const useReturnFocus = (opened: boolean, fallback?: () => HTMLElement | null): void => {
  const instead = useRef(fallback);
  const returning = useRef<number | undefined>(undefined);
  useLayoutEffect(() => { instead.current = fallback; });
  useLayoutEffect(() => {
    if (!opened) return undefined;
    window.clearTimeout(returning.current);
    const opener = openerNow();
    if (opener === null) return undefined;
    const holder = opener.closest<HTMLElement>(HOLDERS);
    return () => {
      const atClose = document.activeElement;
      // After the closing render, once the closed surface has let go of the focus.
      returning.current = window.setTimeout(() => {
        const now = document.activeElement;
        if (now !== null && now !== document.body && now !== atClose) return;
        const back = opener.isConnected ? opener : (instead.current?.() ?? null);
        if (back === null) focusHolder(holder);
        else back.focus({ preventScroll: true });
      });
    };
  }, [opened]);
};

/**
 * For a form that opens in place of the button that opens it: the ref that button takes. The button
 * that comes back once the form is closed gets the focus.
 */
export const useOpenerFocus = (opened: boolean): RefObject<HTMLButtonElement | null> => {
  const button = useRef<HTMLButtonElement>(null);
  useReturnFocus(opened, () => button.current);
  return button;
};

/**
 * For a question whose yes takes away the entry that asked it, its button and the question with it:
 * what to call on that yes. The section that held the entry then gets the focus, unless the person
 * has moved it on.
 */
export const useFocusAfterRemoval = (opened: boolean): (() => void) => {
  const agreed = useRef(false);
  const holding = useRef<HTMLElement | null>(null);
  useLayoutEffect(() => {
    if (opened) holding.current = openerNow()?.closest<HTMLElement>(HOLDERS) ?? null;
  }, [opened]);
  useLayoutEffect(
    () => () => {
      if (!agreed.current) return;
      const holder = holding.current;
      // After the render that takes the entry away.
      window.setTimeout(() => {
        if (document.activeElement === null || document.activeElement === document.body) focusHolder(holder);
      });
    },
    [],
  );
  return () => { agreed.current = true; };
};
