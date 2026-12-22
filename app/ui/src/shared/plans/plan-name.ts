const spaced = (name: string): string => name.trim().split(/\s+/).join(" ");

/** Whether two names are one plan's, as the core compares them: whatever their case, their spaces and the way their accents were typed. */
export const readAlike = (left: string, right: string): boolean => spaced(left).localeCompare(spaced(right), undefined, { sensitivity: "accent" }) === 0;
