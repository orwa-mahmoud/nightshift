import type { HealthWords } from "./health.js";

/** Paths the local server serves; the UI and the server read them from here only. */
export const API_PATHS = {
  projects: "/api/projects",
  plugin: "/api/plugin",
  events: "/api/events",
  /** GET `?word=`: proof that this server holds the key its record names, for a start that looks for it. It takes no key. */
  instance: "/api/instance",
  /** POST a `SignInRequest`: a browser gives the code of its link and gets a `SignedIn`. It takes no key. */
  signIn: "/api/sign-in",
  usage: "/api/usage",
  projectHistory: "/api/projects/:projectId/history",
} as const;

/** The HTTP statuses the server answers with, by name. */
export const HTTP_STATUS = {
  ok: 200,
  created: 201,
  accepted: 202,
  noContent: 204,
  partialContent: 206,
  seeOther: 303,
  badRequest: 400,
  unauthorized: 401,
  forbidden: 403,
  notFound: 404,
  methodNotAllowed: 405,
  conflict: 409,
  payloadTooLarge: 413,
  unsupportedMediaType: 415,
  rangeNotSatisfiable: 416,
  internalError: 500,
} as const;

/**
 * Who may call `/api/`. A program on the same computer sends the app's private key in `headerName`. A
 * browser never gets that key: the link that opens the app holds a code in `codeParam`, good for one
 * browser, once, and the page trades it for a session, which it sends in `sessionHeader`. What a browser
 * loads by itself, without headers (an image, a record's file, the live stream), takes the session's
 * pass in `passParam`.
 */
export const AUTH = {
  codeParam: "code",
  headerName: "x-nightshift-key",
  sessionHeader: "x-nightshift-session",
  passParam: "pass",
} as const;

export interface SignInRequest {
  readonly code: string;
}

/** What a browser signed in with: both good for this server, until it stops. */
export interface SignedIn {
  readonly session: string;
  readonly pass: string;
}

/** Codes the server sends instead of words; the UI turns each into a sentence from its locale files. */
export const ERROR_CODES = {
  unauthorized: "unauthorized",
  forbiddenOrigin: "forbidden-origin",
  forbiddenHost: "forbidden-host",
  notFound: "not-found",
  internal: "internal",
  invalidSettings: "invalid-settings",
  unsupportedImage: "unsupported-image",
  imageTooLarge: "image-too-large",
  invalidRequest: "invalid-request",
  /** A conversation whose agent is answering is stopped before it is deleted. */
  conversationAnswering: "conversation-answering",
  /** A session a program still works is not opened a second time. */
  sessionRuns: "session-runs",
  /** An agent takes a session up again in the folder it worked in, which is not there any more. */
  sessionFolderGone: "session-folder-gone",
  /** The session's agent cannot take it up again. */
  sessionNotOpened: "session-not-opened",
  /** A planning council's conversation goes with its council. */
  conversationInCouncil: "conversation-in-council",
  noScreen: "no-screen",
  unknownProject: "unknown-project",
  pluginMissing: "plugin-missing",
  nsRefused: "ns-refused",
  /** GitHub's `gh` command, which reads issues, is not installed. */
  githubCommandMissing: "github-command-missing",
  githubSignedOut: "github-signed-out",
  /** GitHub answered something else; the detail carries its words. */
  githubFailed: "github-failed",
  /** Someone else's answer to the decision took effect first; the body carries the decision as it stands. */
  decisionAnswered: "decision-answered",
  planChanged: "plan-changed",
  /** A plan's file could not be written, and stands as it did; the log has the cause. */
  planNotSaved: "plan-not-saved",
  /** A conversation's line of waiting messages changed since the window last read it; the body carries the line as it stands. */
  lineChanged: "line-changed",
  /** A message carries an attachment that is gone or that its agent cannot take; the body lists each, and nothing was sent. */
  attachmentsRefused: "attachments-refused",
  /** `ns catalog` refused a change; the body names why. */
  catalogRefused: "catalog-refused",
  /** An entry's text fails its catalog's check and was not saved; the body lists the problems. */
  catalogBroken: "catalog-broken",
  /** A skill to import needs another short name: the person has one of that name, or its own cannot be used. */
  skillNameNeeded: "skill-name-needed",
  /** What was given to import holds no skill. */
  notASkill: "not-a-skill",
  /** The file changed since it was opened; it stands as it does now. */
  fileChanged: "file-changed",
  /** Newer screens could not be fetched or checked; the ones served stay. */
  updateFailed: "update-failed",
} as const;

export type ErrorCode = (typeof ERROR_CODES)[keyof typeof ERROR_CODES];

export interface ErrorBody {
  readonly error: ErrorCode;
  /** For a refused request, what was wrong with it, in English for logs and agents. */
  readonly detail?: string;
  /** What a page words `detail` from, when the core sends it. */
  readonly words?: HealthWords;
}
