/** The part of `path` below `folder`, written with `/`; null when it is not inside. */
const below = (path: string, folder: string | undefined): string | null => {
  const separator = path.charAt(folder?.length ?? 0);
  if (folder === undefined || !path.startsWith(folder) || !["/", "\\"].includes(separator)) return null;
  const rest = path.slice(folder.length + 1);
  return separator === "/" ? rest : rest.replaceAll("\\", "/");
};

/** A path as a setting keeps it, so it holds for a teammate too: from the folder it is read from, else from the home folder as `~` where that is known, else in full. */
export const shortPath = (path: string, { from, home }: Readonly<{ from: string | undefined; home: string | undefined }>): string => {
  const fromHome = below(path, home);
  return below(path, from) ?? (fromHome === null ? path : `~/${fromHome}`);
};
