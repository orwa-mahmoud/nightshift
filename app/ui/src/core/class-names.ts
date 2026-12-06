/** Joins CSS class names, leaving out any a stylesheet does not define. */
export const classNames = (...names: readonly (string | undefined)[]): string =>
  names.filter((name): name is string => name !== undefined && name !== "").join(" ");
