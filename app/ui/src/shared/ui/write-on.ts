/**
 * Given as the `ref` of a field that opens with a text to change: writing goes on where the text ends,
 * where a field that only takes the focus starts in front of its first word.
 */
export const writeOn = (field: HTMLTextAreaElement | null): void => {
  field?.focus();
  field?.setSelectionRange(field.value.length, field.value.length);
};
