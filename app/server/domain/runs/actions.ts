export class InvalidRunActionError extends Error {
  constructor(readonly field: string) {
    super(`run action field ${field} is not valid`);
    this.name = "InvalidRunActionError";
  }
}

export interface StartRequest {
  readonly plan: string;
  readonly host: string;
  readonly background: boolean;
  readonly model: string | null;
  readonly effort: string | null;
  readonly settings: string | null;
  readonly branch: string | null;
}

export interface StopRequest {
  readonly reason: string | null;
}

export interface MessageRequest {
  readonly text: string;
}

const PLAN = /^[A-Za-z0-9][A-Za-z0-9._-]*$/;
const HOST = /^[a-z][a-z0-9-]*$/;
const NAME = /^[A-Za-z0-9][A-Za-z0-9._-]*$/;
const BRANCH = /^[A-Za-z0-9][A-Za-z0-9._/-]*$/;
const START_KEYS = new Set(["plan", "host", "background", "model", "effort", "settings", "branch"]);

const isRecord = (value: unknown): value is Readonly<Record<string, unknown>> =>
  typeof value === "object" && value !== null && !Array.isArray(value);

const rejectUnknown = (body: Readonly<Record<string, unknown>>, allowed: ReadonlySet<string>): void => {
  for (const key of Object.keys(body)) {
    if (!allowed.has(key)) throw new InvalidRunActionError(key);
  }
};

const optionalName = (value: unknown, field: string, pattern: RegExp): string | null => {
  if (value === undefined) return null;
  if (typeof value !== "string" || value.length > 200 || value.includes("..") || !pattern.test(value)) {
    throw new InvalidRunActionError(field);
  }
  return value;
};

export const parseStart = (body: unknown): StartRequest => {
  if (!isRecord(body)) throw new InvalidRunActionError("body");
  rejectUnknown(body, START_KEYS);
  const plan = body["plan"];
  const host = body["host"];
  if (typeof plan !== "string" || !PLAN.test(plan)) throw new InvalidRunActionError("plan");
  if (typeof host !== "string" || !HOST.test(host)) throw new InvalidRunActionError("host");
  const background = body["background"];
  if (background !== undefined && typeof background !== "boolean") throw new InvalidRunActionError("background");
  return {
    plan,
    host,
    background: background === true,
    model: optionalName(body["model"], "model", NAME),
    effort: optionalName(body["effort"], "effort", NAME),
    settings: optionalName(body["settings"], "settings", NAME),
    branch: optionalName(body["branch"], "branch", BRANCH),
  };
};

export const parseStop = (body: unknown): StopRequest => {
  if (body === undefined || body === null) return { reason: null };
  if (!isRecord(body)) throw new InvalidRunActionError("body");
  rejectUnknown(body, new Set(["reason"]));
  const reason = body["reason"];
  if (reason === undefined) return { reason: null };
  if (typeof reason !== "string" || reason.length > 200 || reason.trim() === "" || /[\r\n\0]/.test(reason)) {
    throw new InvalidRunActionError("reason");
  }
  return { reason };
};

export const parseMessage = (body: unknown): MessageRequest => {
  if (!isRecord(body)) throw new InvalidRunActionError("body");
  rejectUnknown(body, new Set(["text"]));
  const text = body["text"];
  if (typeof text !== "string" || text.length > 20_000 || text.trim() === "" || text.includes("\0")) {
    throw new InvalidRunActionError("text");
  }
  return { text };
};
