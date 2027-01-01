/** How long after the last key something a person types is looked up, in milliseconds. */
export const CHECK_AFTER_MS = 250;

/** Every key the query cache uses, so a live event can mark exactly what it changed as stale. */
export const QUERY_KEYS = {
  projects: ["projects"],
  projectsOverview: ["projects", "overview"],
  /** What deleting a project's Nightshift files takes. */
  removal: (projectId: string) => ["projects", projectId, "removal"] as const,
  plugin: ["plugin"],
  settings: ["settings"],
  person: ["settings", "person"],
  agents: ["agents"],
  updates: ["updates"],
  startCommand: ["start-command"],
  agent: (host: string) => ["agents", host] as const,
  /** That an agent was asked again for a model it did not list. */
  modelAskedAgain: (host: string, connection: string, model: string) => ["agents", host, "asked-again", connection, model] as const,
  shifts: (projectId: string) => ["shifts", projectId] as const,
  shift: (projectId: string, shiftId: string) => ["shifts", projectId, shiftId] as const,
  shiftContract: (projectId: string, shiftId: string) => ["shifts", projectId, shiftId, "contract"] as const,
  itemChanges: (projectId: string, shiftId: string, itemId: string) => ["shifts", projectId, shiftId, "item-changes", itemId] as const,
  shiftAgents: (projectId: string, shiftId: string) => ["shifts", projectId, shiftId, "agents"] as const,
  receipt: (projectId: string, shiftId: string, receiptId: string) => ["shifts", projectId, shiftId, "receipt", receiptId] as const,
  recordFile: (projectId: string, path: string) => ["record-file", projectId, path] as const,
  diagram: (text: string, dark: boolean, accent: string) => ["diagram", text, dark, accent] as const,
  receiptCommands: (projectId: string, shiftId: string, receiptId: string) => ["shifts", projectId, shiftId, "receipt", receiptId, "commands"] as const,
  commandOutput: (projectId: string, shiftId: string, callId: string) => ["shifts", projectId, shiftId, "command-output", callId] as const,
  plans: (projectId: string) => ["plans", projectId] as const,
  /** Every plan read so far, with who works each. */
  everyPlan: ["plans"],
  plan: (projectId: string, planKey: string) => ["plans", projectId, planKey] as const,
  branchName: (projectId: string, name: string) => ["projects", projectId, "branch-name", name] as const,
  planAgents: (projectId: string, planKey: string, asked: string) => ["plans", projectId, planKey, "agents", asked] as const,
  planWork: (projectId: string, planKey: string) => ["plans", projectId, planKey, "work"] as const,
  councils: (projectId: string) => ["councils", projectId] as const,
  council: (councilId: string) => ["council", councilId] as const,
  /** Every council read so far, and every project's list of them. */
  everyCouncil: ["council"],
  everyCouncilList: ["councils"],
  findings: (projectId: string) => ["findings", projectId] as const,
  drafts: (projectId: string) => ["drafts", projectId] as const,
  labels: (projectId: string) => ["labels", projectId] as const,
  /** A plan's proposal board. */
  board: (projectId: string, planKey: string) => ["boards", projectId, planKey] as const,
  contractTemplates: (projectId: string) => ["contract-templates", projectId] as const,
  workers: (projectId: string) => ["workers", projectId] as const,
  startOptions: (projectId: string, planKey: string) => ["start-options", projectId, planKey] as const,
  decisions: (projectId: string) => ["decisions", projectId] as const,
  askOwnerOf: (projectId: string) => ["ask-owner", projectId] as const,
  worktreesOf: (projectId: string) => ["worktrees", projectId] as const,
  /** Every setting of a project, a waiting plan or a shift. */
  ruleSettingsOf: (projectId: string) => ["rule-settings", projectId] as const,
  ruleSettings: (projectId: string, place: string) => ["rule-settings", projectId, place] as const,
  /** Under the project's settings, one of which names the rules' file. */
  historyRules: (projectId: string) => ["rule-settings", projectId, "history-rules"] as const,
  history: (projectId: string) => ["history", projectId] as const,
  /** The records the project's condensed history stands for, checked against its summaries. */
  originals: (projectId: string) => ["history", projectId, "originals"] as const,
  /** The same, for one filed shift's archive folder. */
  originalsOf: (projectId: string, folder: string) => ["history", projectId, "originals", folder] as const,
  /** The runtime logs of the project's filed shifts. */
  logs: (projectId: string) => ["history", projectId, "logs"] as const,
  /** The same, for one filed shift's archive folder. */
  logsOf: (projectId: string, folder: string) => ["history", projectId, "logs", folder] as const,
  /** What the project's shifts use of the computer, together and each. */
  projectComputerUse: (projectId: string) => ["history", projectId, "computer-use"] as const,
  health: ["health"],
  /** What runs on the whole computer now. */
  controlRoom: ["control-room"],
  leftWorktrees: (projectId: string) => ["health", "worktrees", projectId] as const,
  running: (projectId: string) => ["running", projectId] as const,
  projectHealth: (projectId: string) => ["health", projectId] as const,
  projectStorage: (projectId: string) => ["health", projectId, "storage"] as const,
  problemReport: (projectId: string, problem: object) => ["problem-report", projectId, problem] as const,
  cleanPreview: (projectId: string, shift: string | null) => ["health", projectId, "clean", shift ?? ""] as const,
  cleanHistory: (projectId: string) => ["health", projectId, "clean-history"] as const,
  sharing: (projectId: string) => ["health", projectId, "sharing"] as const,
  room: (projectId: string) => ["health", projectId, "room"] as const,
  conversation: (projectId: string, label: string) => ["health", projectId, "conversation", label] as const,
  allCatalogs: ["catalogs"],
  catalogs: (place: string) => ["catalogs", place] as const,
  catalogEntry: (place: string, catalog: string, key: string) => ["catalogs", place, catalog, key] as const,
  catalogFolders: (place: string, catalog: string) => ["catalogs", "folders", place, catalog] as const,
  /** What projects keep of the catalogs that one set for every project makes unneeded. */
  catalogCopies: ["catalogs", "copies"] as const,
  /** Under the catalogs, so a change to any catalog reads again which profile each project uses. */
  profileUses: ["catalogs", "profile-uses"] as const,
  /** Under the catalogs, so a copy or a deletion reads it again. */
  profileReach: (projectId: string, profile: string) => ["catalogs", "profile-reach", projectId, profile] as const,
  /** Under the catalogs, so saving a profile reads again which plans and shifts hold its older copy. */
  profileReview: (projectId: string | null, profile: string) => ["catalogs", "profile-review", projectId, profile] as const,
  usage: ["usage"],
  schedules: ["schedules"],
  worktreeChecks: (projectId: string, shiftId: string) => ["worktree-checks", projectId, shiftId] as const,
  /** What deleting a paused shift would take. */
  shiftDeletion: (projectId: string, shiftId: string) => ["shift-deletion", projectId, shiftId] as const,
  shiftDiff: (projectId: string, shiftId: string) => ["shifts", projectId, shiftId, "diff"] as const,
  timeline: (projectId: string, shiftId: string) => ["shifts", projectId, shiftId, "timeline"] as const,
  computerUse: (projectId: string, shiftId: string) => ["shifts", projectId, shiftId, "computer-use"] as const,
  chatSessions: ["chat", "sessions"],
  /** Every folder read so far, which says of each whether it is on the list. */
  everyFolder: ["folders"],
  folders: (path: string | null, files = false) => ["folders", path ?? "~", files] as const,
  foundProjects: ["projects", "found"],
  chatSession: (sessionId: string) => ["chat", "sessions", sessionId] as const,
  characters: ["characters"],
  characterWork: (characterId: string) => ["characters", characterId, "work"] as const,
  skills: ["skills"],
  /** The skills that can be imported: from the agents' own folders, or from the folder named. */
  foundSkills: (folder: string | null) => ["skills", "found", folder] as const,
  skill: (source: string, key: string) => ["skills", source, key] as const,
  delegations: ["delegations"],
  /** What each agent was told, the saved memories, and the files of both. */
  told: ["told"],
  toldSession: (sessionId: string) => ["told", "session", sessionId] as const,
  toldShift: (projectId: string, shiftId: string) => ["told", "shift", projectId, shiftId] as const,
  memories: ["told", "memories"],
  toldFile: (path: string) => ["told", "file", path] as const,
  toldReview: (sessionId: string) => ["told", "review", sessionId] as const,
  toldReviewSize: (of: string, everyAgent: boolean, host: string) => ["told", "review-size", of, everyAgent, host] as const,
  /** The sessions every agent keeps on the computer, and the room Nightshift's own work takes beside them. */
  agentSessions: ["agent-sessions"],
  agentSession: (agent: string, id: string) => ["agent-sessions", agent, id] as const,
  nightshiftRoom: ["agent-sessions", "nightshift"],
  /** What the person is told of their computer, by the limits they set. */
  alerts: ["alerts"],
  /** The sessions one of them is about; apart from the alerts, so that what was chosen for the person stays as they look at it. */
  alertSessions: (kind: string | null) => ["alert-sessions", kind] as const,
  /** What agents wait on the person for. */
  asks: ["asks"],
  /** Every signed action in a project as verification classifies it; the alerts and keys sit under it, so one change marks all three stale. */
  attestation: (projectId: string) => ["attestation", projectId] as const,
  attestationAlerts: (projectId: string) => ["attestation", projectId, "alerts"] as const,
  attestationKeys: (projectId: string) => ["attestation", projectId, "keys"] as const,
  scheduleStarts: (scope: string, projectId: string | null, id: string) => ["schedules", "starts", scope, projectId ?? "", id] as const,
} as const;

/**
 * The first parts of the query keys that read no project records: the person's settings, the
 * agents on the computer, the plugin, conversations and schedules (which have their own events),
 * folders, characters, skills and delegations, the sessions agents keep on the disk, the alerts about the computer, and a diagram drawn from the text it is given. A change to a project's records leaves these as they are.
 */
export const NOT_RECORD_KEYS: ReadonlySet<string> = new Set([QUERY_KEYS.settings[0], QUERY_KEYS.agents[0], QUERY_KEYS.updates[0], QUERY_KEYS.startCommand[0], QUERY_KEYS.plugin[0], QUERY_KEYS.chatSessions[0], QUERY_KEYS.schedules[0], QUERY_KEYS.characters[0], QUERY_KEYS.skills[0], QUERY_KEYS.delegations[0], QUERY_KEYS.asks[0], QUERY_KEYS.controlRoom[0], QUERY_KEYS.agentSessions[0], QUERY_KEYS.alerts[0], QUERY_KEYS.alertSessions(null)[0], QUERY_KEYS.folders(null)[0], QUERY_KEYS.diagram("", false, "")[0]]);

/** How long a page takes a project's records as they were last read, when it opens again: a change of them is told as it happens, and is read then whatever their age. */
export const RECORDS_FRESH_MS = 30_000;

/** The first parts of the query keys that read otherwise as a shift goes on with its work, while no plan, decision, finding or setting changes. */
export const PROGRESS_KEYS: ReadonlySet<string> = new Set([QUERY_KEYS.projects[0], QUERY_KEYS.shifts("")[0], QUERY_KEYS.running("")[0], QUERY_KEYS.everyPlan[0], QUERY_KEYS.workers("")[0], QUERY_KEYS.usage[0], QUERY_KEYS.history("")[0], QUERY_KEYS.told[0]]);

/** Word files: one per feature area, plus `common`. */
export const NAMESPACES = {
  common: "common",
  projects: "projects",
  settings: "settings",
  shifts: "shifts",
  plans: "plans",
  decisions: "decisions",
  approval: "approval",
  drafts: "drafts",
  findings: "findings",
  history: "history",
  usage: "usage",
  catalogs: "catalogs",
  health: "health",
  agents: "agents",
  schedules: "schedules",
  chat: "chat",
  characters: "characters",
  delegation: "delegation",
  attestation: "attestation",
  told: "told",
  controlRoom: "control-room",
} as const;

export const LAYOUT = {
  /** Below this width the dock stays at the bottom. */
  phoneMaxWidth: 600,
  /** Up to this width every list shows its cards; past it, one whose table does not fit does. */
  cardsMaxWidth: 768,
  /** The pointer this close to the edge brings an auto-hidden dock back. */
  revealEdgePx: 8,
  /** The grip has to travel this far before a press becomes a drag, so a click leaves the dock in place. */
  dragStartPx: 4,
  contentMaxWidth: 1440,
  /** The room kept between what floats over the page and the window's edge, and between two floating things. */
  floatEdgePx: 8,
  floatGapPx: 12,
  /** Chat panels that can be open however narrow the window is. */
  chatPanelsAlways: 3,
} as const;
