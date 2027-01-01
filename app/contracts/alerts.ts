/** What the app tells the person of their computer by itself, from the limits they set. An alert never stops or deletes anything. */
export const ALERT_PATHS = {
  /** GET the `AlertsResponse`. */
  now: "/api/control-room/alerts",
  /** GET the `AlertSessions` that the alert named by `kind` is about. */
  sessions: "/api/control-room/alerts/sessions",
  /** POST a `PutAsideRequest`: leave an alert out as it stands. Answers the `AlertsResponse` after it. */
  aside: "/api/control-room/alerts/aside",
  /** POST: show again everything that was put aside. Answers the `AlertsResponse` after it. */
  back: "/api/control-room/alerts/back",
} as const;

/**
 * What is told. `largeConversation`: one that takes much of the disk. `unusedConversations`: those of one agent
 * not used for some days, together. `allSessions`: those of every agent together. `lowDisk`: little is free.
 * `leftProcess`: what an agent started holds memory though the agent is gone. `idleAgent`: an agent that has done
 * nothing for some hours holds memory.
 */
export const ALERT_KINDS = {
  largeConversation: "largeConversation",
  unusedConversations: "unusedConversations",
  allSessions: "allSessions",
  lowDisk: "lowDisk",
  leftProcess: "leftProcess",
  idleAgent: "idleAgent",
} as const;
export type AlertKind = (typeof ALERT_KINDS)[keyof typeof ALERT_KINDS];

/** The kinds whose limits are amounts of memory; the others' are room on the disk. */
export const MEMORY_ALERTS = ["leftProcess", "idleAgent"] as const;
/** The kinds that are told of one agent, which may have limits of its own. */
export const AGENT_ALERTS = ["largeConversation", "unusedConversations", "idleAgent"] as const;

/** A notice is a quiet line. A warning stands out, and shows on the menu too. */
export const ALERT_LEVELS = { notice: "notice", warning: "warning" } as const;
export type AlertLevel = (typeof ALERT_LEVELS)[keyof typeof ALERT_LEVELS];

/** What of a kind is told: nothing, notices only, or both. */
export const ALERT_SHOWS = { off: "off", notice: "notice", both: "both" } as const;
export type AlertShows = (typeof ALERT_SHOWS)[keyof typeof ALERT_SHOWS];

/** From how many bytes on. For the free disk it is from how few. */
export interface AlertLimits {
  readonly notice: number;
  readonly warning: number;
}

export interface AlertRule extends AlertLimits {
  readonly shows: AlertShows;
  /** The days without use, or the hours without work, before it counts; only for the kinds that wait. */
  readonly after?: number;
  /** Other limits for one agent, by its key. */
  readonly agents: Readonly<Record<string, AlertLimits>>;
}

export interface AlertSettings {
  readonly kinds: Readonly<Record<AlertKind, AlertRule>>;
  /** A new warning is also told by the browser's own notification. */
  readonly notify: boolean;
}

export const DEFAULT_ALERTS: AlertSettings = {
  kinds: {
    largeConversation: { shows: "both", notice: 500_000_000, warning: 1_000_000_000, agents: {} },
    unusedConversations: { shows: "both", notice: 1_000_000_000, warning: 5_000_000_000, after: 10, agents: {} },
    allSessions: { shows: "both", notice: 20_000_000_000, warning: 50_000_000_000, agents: {} },
    lowDisk: { shows: "both", notice: 50_000_000_000, warning: 20_000_000_000, agents: {} },
    leftProcess: { shows: "both", notice: 524_288_000, warning: 2_147_483_648, agents: {} },
    idleAgent: { shows: "both", notice: 1_073_741_824, warning: 4_294_967_296, after: 2, agents: {} },
  },
  notify: false,
};

/** The longest wait a kind can be given, in its days or hours. */
export const ALERT_AFTER_MAX = 3650;

/** A change to the alerts: what it names is set, and an agent given null has no limits of its own any more. */
export interface AlertSettingsPatch {
  readonly kinds?: Readonly<Partial<Record<AlertKind, Partial<Omit<AlertRule, "agents">> & { readonly agents?: Readonly<Record<string, AlertLimits | null>> }>>>;
  readonly notify?: boolean;
}

/** Everything of one kind that is past a limit, as one line. */
export interface ControlAlert {
  readonly kind: AlertKind;
  /** The highest of what it is about. */
  readonly level: AlertLevel;
  /** What they take together; for `lowDisk`, what is free. */
  readonly bytes: number;
  /** How many conversations, processes or agents; 1 for `allSessions` and `lowDisk`. */
  readonly count: number;
  /** How many of them are past the warning. */
  readonly warned: number;
  /** The agents they are of, by key. */
  readonly agents: readonly string[];
  readonly after: number | null;
  /** The process each begins with, for the kinds about what runs. */
  readonly processes: readonly { readonly pid: number; readonly startedAt: number | null }[];
}

export interface AlertsResponse {
  /** The warnings first. */
  readonly alerts: readonly ControlAlert[];
  /** How many things past a limit the person put aside. */
  readonly aside: number;
  readonly at: number;
}

export interface AlertSessions {
  readonly sessions: readonly { readonly agent: string; readonly id: string }[];
}

export interface PutAsideRequest {
  readonly kind: AlertKind;
  /** After how many days it may come back though it is no worse. Clearly worse, it comes back at once. */
  readonly days: number;
}

/** The days an alert can be put aside for. */
export const ASIDE_DAYS = { day: 1, week: 7, month: 30 } as const;
