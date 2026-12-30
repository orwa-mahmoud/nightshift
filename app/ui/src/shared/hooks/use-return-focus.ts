import { type RefObject, useLayoutEffect, useRef } from "react";

/** What holds an entry of a page: the section, the dialog or the page it stands in. */
const HOLDERS = "section, [role=dialog], main";

/** What holds `element`, the nearest first. */
const holdersOf = (element: HTMLElement): readonly HTMLElement[] => {
  const holder = element.closest<HTMLElement>(HOLDERS);
  return holder === null ? [] : [holder, ...(holder.parentElement === null ? [] : holdersOf(holder.parentElement))];
};

/** The control that took the focus last, and what holds it. A control that leaves the page lets go of the focus, and this still knows it. */
let lastFocused: EventTarget | null = null;
let lastHolders: readonly HTMLElement[] = [];
document.addEventListener("focusin", (event) => {
  lastFocused = event.target;
  lastHolders = event.target instanceof HTMLElement ? holdersOf(event.target) : [];
});

/** Gives the focus to what held an entry that left the page, so the keyboard and a screen reader go on from there. */
const focusHolder = (holder: HTMLElement | null): void => {
  if (!holder?.isConnected) return;
  if (!holder.hasAttribute("tabindex")) holder.tabIndex = -1;
  holder.focus({ preventScroll: true });
};

const nothingFocused = (): boolean => document.activeElement === null || document.activeElement === document.body;

// A button that takes its own entry off the page, such as Dismiss or Remove, takes the focus with it.
new MutationObserver(() => {
  if (!(lastFocused instanceof HTMLElement) || lastFocused.isConnected || !nothingFocused()) return;
  // The nearest that is still there: a section goes with the last of its entries.
  const holder = lastHolders.find((each) => each.isConnected);
  lastHolders = [];
  if (holder === undefined) return;
  // After a surface that closed with it has given the focus back to its own button.
  window.setTimeout(() => { if (nothingFocused()) focusHolder(holder); });
}).observe(document, { childList: true, subtree: true });

/** What is pressed rather than written in: it may be focused again without opening anything. */
const PRESSED = "button, [type=checkbox], [type=radio]";

/** The pressed control that has the focus, or would have it were it not disabled while its press is carried out. */
let pressed: EventTarget | null = null;
document.addEventListener("focusin", ({ target }) => { pressed = target instanceof Element && target.matches(PRESSED) ? target : null; });
document.addEventListener("focusout", ({ target }) => {
  if (target instanceof Element && !target.matches(":disabled")) pressed = null;
});

// A control that is disabled loses the focus without a word, and gets it back once it is ready again.
new MutationObserver((changes) => {
  if (!(pressed instanceof HTMLElement) || !changes.some(({ target }) => target === pressed)) return;
  if (nothingFocused() && !pressed.matches(":disabled")) pressed.focus({ preventScroll: true });
}).observe(document, { subtree: true, attributeFilter: ["disabled"] });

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
  useFocusBack(opened, fallback, false);
};

/** As {@link useReturnFocus}; `leavesAtOnce` for a surface that is gone with its closing render, so what still has the focus then stands elsewhere and keeps it. */
const useFocusBack = (opened: boolean, fallback: (() => HTMLElement | null) | undefined, leavesAtOnce: boolean): void => {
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
        if (!nothingFocused() && (leavesAtOnce || now !== atClose)) return;
        const back = opener.isConnected ? opener : (instead.current?.() ?? null);
        if (back === null) focusHolder(holder);
        else back.focus({ preventScroll: true });
      });
    };
  }, [opened, leavesAtOnce]);
};

/**
 * For a form that opens in place of the button that opens it: the ref that button takes. The button
 * that comes back once the form is closed gets the focus, unless the person went on to another field meanwhile.
 */
export const useOpenerFocus = (opened: boolean): RefObject<HTMLButtonElement | null> => {
  const button = useRef<HTMLButtonElement>(null);
  useFocusBack(opened, () => button.current, true);
  return button;
};
