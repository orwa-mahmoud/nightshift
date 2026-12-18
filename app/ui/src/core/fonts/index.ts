import type { Script } from "../languages";
import "./base.css";

const MONO = "'IBM Plex Mono', ui-monospace, SFMono-Regular, Menlo, Consolas, monospace";
const LATIN = "'IBM Plex Sans', system-ui, -apple-system, 'Segoe UI', Roboto, sans-serif";

interface ScriptFont {
  /** The face for the script first, then Plex Sans for Latin text inside it, then the system's own. */
  readonly stack: string;
  /** Loads the script's own face; Latin and Cyrillic come with the base faces. */
  readonly load?: () => Promise<unknown>;
}

export const SCRIPT_FONTS: Readonly<Record<Script, ScriptFont>> = {
  latin: { stack: LATIN },
  cyrillic: { stack: LATIN },
  arabic: {
    stack: `'IBM Plex Sans Arabic', 'IBM Plex Sans', 'Geeza Pro', 'Segoe UI', 'Noto Sans Arabic', sans-serif`,
    load: () => import("./arabic.css"),
  },
  devanagari: {
    stack: `'IBM Plex Sans Devanagari', 'IBM Plex Sans', 'Kohinoor Devanagari', 'Nirmala UI', 'Noto Sans Devanagari', sans-serif`,
    load: () => import("./devanagari.css"),
  },
  japanese: {
    stack: `'IBM Plex Sans JP', 'IBM Plex Sans', 'Hiragino Sans', 'Yu Gothic UI', 'Noto Sans JP', sans-serif`,
    load: () => import("./japanese.css"),
  },
  chinese: {
    stack: `'IBM Plex Sans SC', 'IBM Plex Sans', 'PingFang SC', 'Microsoft YaHei UI', 'Noto Sans SC', sans-serif`,
    load: () => import("./chinese.css"),
  },
};

export const MONO_STACK = MONO;
