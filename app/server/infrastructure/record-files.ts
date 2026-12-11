import { constants, type Dirent } from "node:fs";
import { lstat, open, readdir, type FileHandle } from "node:fs/promises";

/** Windows has no O_NOFOLLOW; there the lstat check before opening is what refuses a link. */
const READ_FLAGS = constants.O_RDONLY | ("O_NOFOLLOW" in constants ? constants.O_NOFOLLOW : 0);

const codeOf = (error: unknown): string | undefined =>
  error instanceof Error && "code" in error && typeof error.code === "string" ? error.code : undefined;

/** The path is not there to read: missing, under a file, or a link the read refused to follow. */
export const isAbsent = (error: unknown): boolean => {
  const code = codeOf(error);
  return code === "ENOENT" || code === "ENOTDIR" || code === "ELOOP";
};

/** A regular file's text, or its first `maxBytes` when given; null when the path is absent or not a regular file. */
export const readRecordText = async (path: string, maxBytes?: number): Promise<string | null> => {
  let handle: FileHandle | undefined;
  try {
    const stat = await lstat(path);
    if (!stat.isFile()) return null;
    handle = await open(path, READ_FLAGS);
    if (maxBytes === undefined) return await handle.readFile({ encoding: "utf8" });
    const length = Math.min(stat.size, maxBytes);
    const buffer = Buffer.alloc(length);
    if (length > 0) await handle.read(buffer, 0, length, 0);
    return buffer.toString("utf8");
  } catch (error) {
    if (isAbsent(error)) return null;
    throw error;
  } finally {
    await handle?.close();
  }
};

/** A regular file's bytes; null when the path is absent, not a regular file, or larger than `maxBytes`. */
export const readRecordBytes = async (path: string, maxBytes: number): Promise<Buffer | null> => {
  let handle: FileHandle | undefined;
  try {
    const stat = await lstat(path);
    if (!stat.isFile() || stat.size > maxBytes) return null;
    handle = await open(path, READ_FLAGS);
    return await handle.readFile();
  } catch (error) {
    if (isAbsent(error)) return null;
    throw error;
  } finally {
    await handle?.close();
  }
};

/** Whether the path is a real folder; a link to one is not. */
export const isRecordFolder = async (path: string): Promise<boolean> => {
  try {
    return (await lstat(path)).isDirectory();
  } catch (error) {
    if (isAbsent(error)) return false;
    throw error;
  }
};

/** A folder's entries, or none when the folder is absent. */
export const recordEntries = async (dir: string): Promise<Dirent[]> => {
  try {
    return await readdir(dir, { withFileTypes: true });
  } catch (error) {
    if (isAbsent(error)) return [];
    throw error;
  }
};
