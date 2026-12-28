/** The last name in a path written with slashes: the file's own, or the innermost folder's. */
export const fileNameOf = (path: string): string => path.slice(path.lastIndexOf("/") + 1);

/** The folder a path is in; empty for one that names no folder. */
export const folderOf = (path: string): string => path.slice(0, Math.max(path.lastIndexOf("/"), 0));
