/** The person's home folder, as a path a person reads writes it. */
export const HOME = "~";

/** `path` with the home folder written as `~`; as it is when it is outside that folder, or while the folder is not known. */
export const fromHome = (path: string, home: string | null): string => {
  if (home === null || home === "" || !path.startsWith(home)) return path;
  const inside = path.slice(home.length);
  return inside === "" || inside.startsWith("/") || inside.startsWith("\\") ? `${HOME}${inside}` : path;
};
