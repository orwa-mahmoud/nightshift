import type { AlertSettings, AlertSettingsPatch } from "./alerts.js";
import type { ApprovalPolicy } from "./catalog.js";

export const THEME_MODES = { light: "light", dark: "dark", system: "system" } as const;
export type ThemeMode = (typeof THEME_MODES)[keyof typeof THEME_MODES];

export const DOCK_SIDES = { bottom: "bottom", top: "top", left: "left", right: "right" } as const;
export type DockSide = (typeof DOCK_SIDES)[keyof typeof DOCK_SIDES];

export const DOCK_VISIBILITY = { shown: "shown", collapsed: "collapsed", autoHide: "auto-hide" } as const;
export type DockVisibility = (typeof DOCK_VISIBILITY)[keyof typeof DOCK_VISIBILITY];

/** The window's sides a floating button measures its place from; start and end follow the reading direction. */
export const INLINE_EDGES = { start: "start", end: "end" } as const;
export type InlineEdge = (typeof INLINE_EDGES)[keyof typeof INLINE_EDGES];
export const BLOCK_EDGES = { top: "top", bottom: "bottom" } as const;
export type BlockEdge = (typeof BLOCK_EDGES)[keyof typeof BLOCK_EDGES];

/**
 * Where the assistant's button sits: how far, in pixels, from the nearer side and from the nearer of
 * the top and bottom. Measured from the nearer edges, it keeps its spot when the window is resized.
 */
export interface AssistantPlace {
  readonly inline: InlineEdge;
  readonly inlineOffset: number;
  readonly block: BlockEdge;
  readonly blockOffset: number;
}

/** The furthest, in pixels, a place may sit from its edges; past it, the window is the limit. */
export const ASSISTANT_OFFSET_MAX = 4000;

export const DEFAULT_ASSISTANT_PLACE: AssistantPlace = { inline: INLINE_EDGES.end, inlineOffset: 20, block: BLOCK_EDGES.bottom, blockOffset: 20 };

const isOffset = (value: unknown): value is number => typeof value === "number" && Number.isInteger(value) && value >= 0 && value <= ASSISTANT_OFFSET_MAX;

export const isAssistantPlace = (value: unknown): value is AssistantPlace => {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return false;
  const place = value as Record<string, unknown>;
  return (
    Object.keys(place).length === 4 &&
    (Object.values(INLINE_EDGES) as unknown[]).includes(place.inline) &&
    (Object.values(BLOCK_EDGES) as unknown[]).includes(place.block) &&
    isOffset(place.inlineOffset) &&
    isOffset(place.blockOffset)
  );
};

/** Where a chat panel stands and how large it is, measured from the nearer edges like the assistant's button. */
export interface ChatPanelPlace extends AssistantPlace {
  readonly width: number;
  readonly height: number;
}

/** A chat panel's size, in pixels: as it first opens, and the smallest it is made. */
export const CHAT_PANEL_SIZE = { width: 420, height: 640, minWidth: 320, minHeight: 280 } as const;

/** The most chat panels open next to each other: a kept place is for the first, the second, and so on up to it. */
export const CHAT_PANELS_MAX = 12;

/** The kept places of the chat panels, by the panel's number from 1. One without a place stands beside the assistant's button. */
export type ChatPanelPlaces = Readonly<Record<string, ChatPanelPlace>>;

export const BACKGROUND_CHOICES = { shipped: "shipped", own: "own", none: "none" } as const;
export type BackgroundChoice = (typeof BACKGROUND_CHOICES)[keyof typeof BACKGROUND_CHOICES];

/** The ready-made colours a person picks an accent from, each one of the theme's colour scales. */
export const NAMED_COLORS = ["indigo", "blue", "cyan", "teal", "green", "lime", "yellow", "orange", "red", "pink", "grape", "violet"] as const;
export type NamedColor = (typeof NAMED_COLORS)[number];

/** A colour the person mixed themselves, as `#rrggbb`. */
export const HEX_COLOR = /^#[0-9a-f]{6}$/;

/** One of the ready-made colours by name, or a `#rrggbb` colour of the person's own. */
export type AccentColor = NamedColor | `#${string}`;

export const isAccentColor = (value: unknown): value is AccentColor =>
  typeof value === "string" && ((NAMED_COLORS as readonly string[]).includes(value) || HEX_COLOR.test(value));

/** The main colour marks what is chosen and what to press; the second colour joins it in bars and charts. */
export interface AppColors {
  readonly primary: AccentColor;
  readonly secondary: AccentColor;
}

/** The colours the app starts with. */
export const DEFAULT_COLORS: AppColors = { primary: "indigo", secondary: "violet" };

/**
 * How large the app's text reads, as a percent of the type scale's own sizes; every level grows
 * together. Past 150 the browser's own zoom is the better tool: it grows the whole layout with the text.
 */
export const TEXT_SCALE = { min: 80, max: 150, step: 5, default: 100 } as const;

export const isTextScale = (value: unknown): value is number =>
  typeof value === "number" && Number.isInteger(value) && value >= TEXT_SCALE.min && value <= TEXT_SCALE.max && value % TEXT_SCALE.step === 0;

/** How rounded corners are, from nearly square to soft. */
export const CORNERS = { sharp: "sharp", standard: "standard", round: "round" } as const;
export type Corners = (typeof CORNERS)[keyof typeof CORNERS];

/** How much room sits between and inside things. */
export const DENSITIES = { compact: "compact", comfortable: "comfortable", spacious: "spacious" } as const;
export type Density = (typeof DENSITIES)[keyof typeof DENSITIES];

/** Whether a conversation shows the tools its agent called, folded into a line each time. */
export const DEFAULT_SHOW_TOOL_CALLS = true;

/**
 * The share of a model's window, in percent, from which the ring by the composer turns amber
 * and then red, with the range either may be set in.
 */
export const CONTEXT_THRESHOLDS = { amber: 60, red: 80, min: 1, max: 100 } as const;
export interface ContextThresholds {
  readonly amber: number;
  readonly red: number;
}

/**
 * What the person sets about files and records attached to a message. With no limit set, the
 * only limits are the ones each agent's host has.
 */
export interface AttachmentSettings {
  /** The largest attachment, in bytes, a message may carry; null sets none. */
  readonly maxBytes: number | null;
}

export const DEFAULT_ATTACHMENTS: AttachmentSettings = { maxBytes: null };

/** How the app's conversations use the person's machine and an agent's context; 0 sets no limit. */
export interface ChatSettings {
  /** Minutes an agent may sit idle before its process ends, to come back on the next message; 0 keeps it running. */
  readonly idleStopMinutes: number;
  /** Characters of an earlier conversation an agent that joins it is handed, newest kept; 0 hands it all. */
  readonly handoffChars: number;
}

export const DEFAULT_CHAT: ChatSettings = { idleStopMinutes: 10, handoffChars: 60000 };

/** How characters show. */
export interface CharacterSettings {
  /** Show agents by their host and model alone: no character names, avatars or role labels. */
  readonly plain: boolean;
}

export const DEFAULT_CHARACTERS: CharacterSettings = { plain: false };

/** The warnings about a plan the person can turn on. A project's own choice wins over theirs. */
export const PLAN_WARNINGS = ["noGates", "noEvidence"] as const;
export type PlanWarning = (typeof PLAN_WARNINGS)[number];
export type PlanWarningSettings = Readonly<Record<PlanWarning, boolean>>;

export const DEFAULT_PLAN_WARNINGS: PlanWarningSettings = { noGates: false, noEvidence: false };

/** What a model picker is for: a conversation, or one of a shift's three roles. */
export const MODEL_ROLES = { chat: "chat", coordinator: "coordinator", builder: "builder", reviewer: "reviewer" } as const;
export type ModelRole = (typeof MODEL_ROLES)[keyof typeof MODEL_ROLES];

/** A connection as the model choices name it: its agent, a slash, its own id. Models of two connections never share a choice. */
export const MODEL_CONNECTION_KEY = /^[a-z0-9][a-z0-9-]*\/[A-Za-z0-9][A-Za-z0-9._-]*$/;
/** A project as the model choices name it: its id in the app. */
export const MODEL_PROJECT_KEY = /^[A-Za-z0-9_-]+$/;
/** The longest model id a choice names. */
export const MODEL_ID_MAX = 200;

/** The connection key of an agent's connection. */
export const modelConnectionKey = (host: string, connection: string): string => `${host}/${connection}`;

/** The person's choices about the models one connection offers. */
export interface ModelChoices {
  /** Model ids in the order every picker lists them. A model not named follows, in the agent's own order. */
  readonly order: readonly string[];
  /** Models left out of the pickers; each keeps working where it is already chosen. */
  readonly hidden: readonly string[];
  /** Models offered for no new choice; where one is still chosen, the app says so. */
  readonly disabled: readonly string[];
}

/** Every choice about models, kept with the person's settings. */
export interface ModelPreferences {
  /** By connection key. */
  readonly connections: Readonly<Record<string, ModelChoices>>;
  /** Another order for one role: by role, then by connection key. */
  readonly roles: Readonly<Partial<Record<ModelRole, Readonly<Record<string, readonly string[]>>>>>;
  /** Another order for one project: by project id, then by connection key. */
  readonly projects: Readonly<Record<string, Readonly<Record<string, readonly string[]>>>>;
}

export const NO_MODEL_PREFERENCES: ModelPreferences = { connections: {}, roles: {}, projects: {} };

/** A change to the model choices: each entry named is set, and a null entry is forgotten. */
export interface ModelPreferencesPatch {
  readonly connections?: Readonly<Record<string, Partial<ModelChoices> | null>>;
  readonly roles?: Readonly<Partial<Record<ModelRole, Readonly<Record<string, readonly string[] | null>> | null>>>;
  readonly projects?: Readonly<Record<string, Readonly<Record<string, readonly string[] | null>> | null>>;
}

/** The kind a new comment on a receipt starts as; the person can pick another for each comment. */
export const DEFAULT_COMMENT_KINDS = { note: "note", question: "question", request: "request" } as const;
export type DefaultCommentKind = (typeof DEFAULT_COMMENT_KINDS)[keyof typeof DEFAULT_COMMENT_KINDS];
export const SHIPPED_COMMENT_KIND: DefaultCommentKind = DEFAULT_COMMENT_KINDS.note;

/** Standard contrast, or high: solid panels, stronger edges and brighter secondary text. */
export const CONTRASTS = { standard: "standard", high: "high" } as const;
export type Contrast = (typeof CONTRASTS)[keyof typeof CONTRASTS];

/** Animate as the system asks, or always keep still. */
export const MOTIONS = { system: "system", reduced: "reduced" } as const;
export type Motion = (typeof MOTIONS)[keyof typeof MOTIONS];

/** How the app looks beyond its theme: colours, text size, corners, room, contrast and motion. */
export interface AppAppearance {
  readonly colors: AppColors;
  readonly textScale: number;
  readonly corners: Corners;
  readonly density: Density;
  readonly contrast: Contrast;
  readonly motion: Motion;
}

/** The look the app starts with, and the one "restore" brings back. */
export const DEFAULT_APPEARANCE: AppAppearance = {
  colors: DEFAULT_COLORS,
  textScale: TEXT_SCALE.default,
  corners: CORNERS.standard,
  density: DENSITIES.comfortable,
  contrast: CONTRASTS.standard,
  motion: MOTIONS.system,
};

/**
 * The engines that turn speech into text and text into speech. Each one listed has an adapter in
 * the app; the browser's own engine is the one every browser with speech support carries.
 */
export const VOICE_ENGINES = { browser: "browser" } as const;
export type VoiceEngineId = (typeof VOICE_ENGINES)[keyof typeof VOICE_ENGINES];

/** Hold the microphone while speaking, or switch it on and speak until it is switched off. */
export const VOICE_MODES = { pushToTalk: "push-to-talk", handsFree: "hands-free" } as const;
export type VoiceMode = (typeof VOICE_MODES)[keyof typeof VOICE_MODES];

/** The person's answer to sending their voice to an engine; no answer yet means they are asked. */
export const VOICE_CONSENTS = { granted: "granted", refused: "refused" } as const;
export type VoiceConsent = (typeof VOICE_CONSENTS)[keyof typeof VOICE_CONSENTS];

/** The speech language choice that follows the app's language instead of naming one. */
export const FOLLOW_APP_LANGUAGE = "app";

/** A spoken language as a tag: a language, then any script or region, such as `ar` or `en-GB`. */
export const SPEECH_LANGUAGE = /^[A-Za-z]{2,3}(-[A-Za-z0-9]{2,8})*$/;

/** The longest name an engine may give one of its voices. */
export const VOICE_ID_MAX = 512;

export interface VoiceSettings {
  readonly engine: VoiceEngineId;
  readonly mode: VoiceMode;
  /** The language to dictate and read in, or null to follow the app's language. */
  readonly language: string | null;
  /** Read each answer aloud as it arrives. */
  readonly autoRead: boolean;
  /** The voice to read each language in, by the engine's own name for it; a language left out takes the engine's choice. */
  readonly voices: Readonly<Record<string, string>>;
  /** The person's answer for each engine they were asked about. */
  readonly consent: Readonly<Partial<Record<VoiceEngineId, VoiceConsent>>>;
}

export const DEFAULT_VOICE: VoiceSettings = {
  engine: VOICE_ENGINES.browser,
  mode: VOICE_MODES.pushToTalk,
  language: null,
  autoRead: false,
  voices: {},
  consent: {},
};

/** A change to the voice settings; in `voices` and `consent`, null forgets one entry. */
export interface VoicePatch {
  readonly engine?: VoiceEngineId;
  readonly mode?: VoiceMode;
  readonly language?: string | null;
  readonly autoRead?: boolean;
  readonly voices?: Readonly<Record<string, string | null>>;
  readonly consent?: Readonly<Partial<Record<VoiceEngineId, VoiceConsent | null>>>;
}

/** The language choice that follows the browser instead of naming a language. */
export const FOLLOW_BROWSER_LANGUAGE = "browser";

/** The person's own choices for the app. They live in their app folder, never in a project. */
export interface AppSettings extends AppAppearance {
  readonly theme: ThemeMode;
  /** A language folder's code, or null to follow the browser. */
  readonly language: string | null;
  readonly dock: { readonly side: DockSide; readonly visibility: DockVisibility };
  readonly background: BackgroundChoice;
  readonly assistantPlace: AssistantPlace;
  readonly chatPanels: ChatPanelPlaces;
  readonly voice: VoiceSettings;
  readonly attachments: AttachmentSettings;
  readonly chat: ChatSettings;
  readonly characters: CharacterSettings;
  /** Left out by a core that does not send it yet. */
  readonly planWarnings?: PlanWarningSettings;
  /** What the person is told of their computer, and from which figures. Left out by a core that does not send it yet. */
  readonly alerts?: AlertSettings;
  readonly showToolCalls: boolean;
  readonly commentKind: DefaultCommentKind;
  readonly contextThresholds: ContextThresholds;
  readonly models: ModelPreferences;
  /** The first visit's tour was shown and closed; false opens it. */
  readonly tourSeen: boolean;
  /** Look up newer versions of Nightshift twice a day. */
  readonly updateChecks: boolean;
  /** Which of an agent's changes the person is asked about first. Only their own click changes it. */
  readonly askBefore: ApprovalPolicy;
}

export interface SettingsResponse {
  readonly settings: AppSettings;
  readonly hasOwnBackground: boolean;
}

export interface SettingsPatch {
  readonly theme?: ThemeMode;
  readonly language?: string | null;
  readonly dock?: Partial<AppSettings["dock"]>;
  readonly background?: BackgroundChoice;
  readonly assistantPlace?: AssistantPlace;
  /** The places named are changed, the others stay. */
  readonly chatPanels?: ChatPanelPlaces;
  readonly showToolCalls?: boolean;
  readonly commentKind?: DefaultCommentKind;
  readonly contextThresholds?: Partial<ContextThresholds>;
  readonly models?: ModelPreferencesPatch;
  readonly tourSeen?: boolean;
  readonly updateChecks?: boolean;
  readonly askBefore?: ApprovalPolicy;
  readonly colors?: Partial<AppColors>;
  readonly textScale?: number;
  readonly corners?: Corners;
  readonly density?: Density;
  readonly contrast?: Contrast;
  readonly motion?: Motion;
  readonly voice?: VoicePatch;
  readonly attachments?: Partial<AttachmentSettings>;
  readonly chat?: Partial<ChatSettings>;
  readonly characters?: Partial<CharacterSettings>;
  readonly planWarnings?: Partial<PlanWarningSettings>;
  readonly alerts?: AlertSettingsPatch;
}

/** The kinds of the person's own acts that can carry their signature. */
export const SIGNED_ACTS = ["decisions", "plans", "starts", "reviews"] as const;
export type SignedAct = (typeof SIGNED_ACTS)[number];

/** Whether what the person does is signed, and with which key. While `on` is false nothing is signed, and no key is made or asked for. */
export interface PersonSigning extends Readonly<Record<SignedAct, boolean>> {
  readonly on: boolean;
  /** The short code of the key they sign with, for a teammate to compare; null while they hold none. */
  readonly fingerprint: string | null;
  /** In the answer to the change that turned it on: whether that change made the key, rather than take one they held. */
  readonly keyMade?: boolean;
}

/**
 * Who the person is on their records, for every project on their computer. It lives in their own
 * Nightshift folder, never in a project; `ns person` reads and changes the same one.
 */
export interface PersonSetting {
  /** The name their records carry; empty while they set none, and Git's is used. */
  readonly name: string;
  /** The name of the computer they work on, shown beside theirs; empty when it has none. */
  readonly computer: string;
  /** Git's user name, used while `name` is empty; empty when Git has none. A project may set its own. */
  readonly gitName: string;
  readonly signing: PersonSigning;
}

/** A change to the person's setting: a field left out stays, an empty name is taken off. Turning signing on also makes their key when they hold none, and turns on every kind of act not named; `signing` needs the person's own click (`PERSON_CLICK_HEADER`). */
export interface PersonPatch {
  readonly name?: string;
  readonly computer?: string;
  readonly signing?: Partial<Readonly<Record<"on" | SignedAct, boolean>>>;
}

export const SETTINGS_PATHS = {
  settings: "/api/settings",
  /** GET the `PersonSetting`; PUT a `PersonPatch`, which answers it after the change. */
  person: "/api/settings/person",
  background: "/api/settings/background",
  clientErrors: "/api/client-errors",
} as const;

/** Image types and the largest file a person can set as their own background. */
export const BACKGROUND_IMAGE_TYPES = ["image/webp", "image/png", "image/jpeg"] as const;
export const BACKGROUND_MAX_BYTES = 15 * 1024 * 1024;

export interface ClientErrorReport {
  readonly message: string;
  readonly stack: string | null;
  readonly path: string;
}
