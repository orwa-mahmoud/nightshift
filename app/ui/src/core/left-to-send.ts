/** What a message box keeps once `sent` went out: whatever was typed after it while it was on its way. */
export const leftToSend = (now: string, sent: string): string => (now.startsWith(sent) ? now.slice(sent.length).trimStart() : now);
