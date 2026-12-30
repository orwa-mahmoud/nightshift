const FIELDS: ReadonlySet<string> = new Set(["INPUT", "TEXTAREA", "SELECT"]);

/** Whether a key press belongs to a field the person is typing in. */
export const isTyping = (target: EventTarget | null): boolean => target instanceof HTMLElement && (FIELDS.has(target.tagName) || target.isContentEditable);
