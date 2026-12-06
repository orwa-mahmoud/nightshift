import { mkdir, readFile, rename, rm, writeFile } from "node:fs/promises";
import { join } from "node:path";
import type { BackgroundImageType } from "../../contracts/settings.js";
import { BACKGROUND_IMAGE_TYPES } from "../../contracts/settings.js";
import type { SettingsStore, StoredImage } from "../application/settings/settings-service.js";

export const SETTINGS_FILE = "settings.json";
const BACKGROUND_BASENAME = "background";
const EXTENSIONS: Readonly<Record<BackgroundImageType, string>> = {
  "image/webp": "webp",
  "image/png": "png",
  "image/jpeg": "jpg",
};

const isMissing = (error: unknown): boolean => error instanceof Error && "code" in error && error.code === "ENOENT";

/** Writes through a temporary file, so a crash never leaves half a file behind. */
const writeAtomically = async (path: string, data: string | Buffer): Promise<void> => {
  const temporary = `${path}.${String(process.pid)}.tmp`;
  await writeFile(temporary, data);
  await rename(temporary, path);
};

/** The person's app folder: settings and their own background, outside every project. */
export const appFolderStore = (folder: string): SettingsStore => {
  const backgroundPath = (type: BackgroundImageType) => join(folder, `${BACKGROUND_BASENAME}.${EXTENSIONS[type]}`);
  return {
    async readSettings() {
      try {
        return JSON.parse(await readFile(join(folder, SETTINGS_FILE), "utf8")) as unknown;
      } catch (error) {
        if (isMissing(error)) return undefined;
        throw new Error(`reading settings from ${join(folder, SETTINGS_FILE)} failed`, { cause: error });
      }
    },
    async writeSettings(settings) {
      await mkdir(folder, { recursive: true });
      await writeAtomically(join(folder, SETTINGS_FILE), `${JSON.stringify(settings, null, 2)}\n`);
    },
    async readBackground(): Promise<StoredImage | undefined> {
      for (const type of BACKGROUND_IMAGE_TYPES) {
        try {
          return { bytes: await readFile(backgroundPath(type)), type };
        } catch (error) {
          if (!isMissing(error)) throw new Error(`reading the background at ${backgroundPath(type)} failed`, { cause: error });
        }
      }
      return undefined;
    },
    async writeBackground(image) {
      await mkdir(folder, { recursive: true });
      await writeAtomically(backgroundPath(image.type), image.bytes);
      for (const type of BACKGROUND_IMAGE_TYPES) {
        if (type !== image.type) await rm(backgroundPath(type), { force: true });
      }
    },
    async removeBackground() {
      for (const type of BACKGROUND_IMAGE_TYPES) await rm(backgroundPath(type), { force: true });
    },
  };
};
