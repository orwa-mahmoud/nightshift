/** A field that holds a date without its time, which a browser reads as empty. */
export const halfType = (field: HTMLElement): void => {
  Object.defineProperty(field, "validity", { configurable: true, value: { badInput: true } });
};
