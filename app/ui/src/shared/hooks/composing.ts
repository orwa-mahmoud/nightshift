/** The key code of a key that goes to the word being composed. */
const TO_THE_WORD = 229;

/**
 * Whether a key only works on a word being composed, as Japanese and Chinese are typed, and so is no
 * command to the app. Safari ends the word before it reports the Enter that ended it, which then shows
 * only by its key code.
 */
export const isComposing = (event: Pick<KeyboardEvent, "isComposing">): boolean => event.isComposing || Reflect.get(event, "keyCode") === TO_THE_WORD;
