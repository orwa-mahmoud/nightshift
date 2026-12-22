/** Fills a field as a browser does, outside `act`, which would hold everything the words lead to until all of it is done. */
export const fill = (field: HTMLElement, value: string): void => {
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set?.call(field, value);
  field.dispatchEvent(new Event("input", { bubbles: true }));
};
