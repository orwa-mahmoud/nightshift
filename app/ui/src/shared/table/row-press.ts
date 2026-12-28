/** What answers a press by itself inside a row or a card. */
const CONTROLS = 'button, a, input, select, textarea, label, [role="button"], [role="checkbox"], [role="menuitem"]';

/** Whether words are selected, as when a drag over a row's words ends in a press on it: the person is copying, not opening. */
export const isCopying = (): boolean => getSelection()?.isCollapsed === false;

/** Whether a press on `card` is meant for the card itself: not for a control in it, a window opened from it, or words being copied. */
export const pressesCard = (card: Element, target: EventTarget): boolean =>
  target instanceof Element && card.contains(target) && target.closest(CONTROLS) === null && !isCopying();
