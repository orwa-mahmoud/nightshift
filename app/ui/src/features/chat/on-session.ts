/** What names the open conversation as the record an action acts on, so the person who is asked about a call sees which one it is. */
export const onSession = (sessionId: string | null): { readonly on?: Readonly<Record<string, string>> } => (sessionId === null ? {} : { on: { sessionId } });
