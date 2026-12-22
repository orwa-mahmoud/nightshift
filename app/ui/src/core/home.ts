/** The person's home folder, as a path a person reads writes it. */
export const HOME = "~";

/** A path from the top of a disk or from the home folder, on any system. */
const WHOLE = /^(?:~(?:\/|$)|[/\\]|[A-Za-z]:[/\\])/;

/** Whether what a person typed says where it is, whatever folder it is read from. */
export const isWholePath = (path: string): boolean => WHOLE.test(path);

/** `path` with the home folder written as `~`; as it is when it is outside that folder, or while the folder is not known. */
export const fromHome = (path: string, home: string | null): string => {
  if (home === null || home === "" || !path.startsWith(home)) return path;
  const inside = path.slice(home.length);
  return inside === "" || inside.startsWith("/") || inside.startsWith("\\") ? `${HOME}${inside}` : path;
};
