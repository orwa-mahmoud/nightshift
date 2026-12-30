import type { ErrorBody, ErrorCode } from "@contracts/api";
import { ERROR_CODES, HTTP_STATUS } from "@contracts/api";
import type { HealthWords } from "@contracts/health";
import { checkConnection } from "./connection";
import { sessionHeaders } from "./session";
import { noteUnsigned } from "./unsigned";

export const NETWORK_ERROR = "network";
export type ApiErrorCode = ErrorCode | typeof NETWORK_ERROR;

/** A failed call, carrying the code the server sent so the screen can say what went wrong. */
export class ApiError extends Error {
  constructor(
    readonly code: ApiErrorCode,
    readonly status: number,
    readonly path: string,
    cause?: unknown,
    /** The server's own reason, when it gave one: what was wrong with the request and what to do. */
    readonly detail?: string,
    /** The whole answer, for a failure whose code comes with more than a reason. */
    readonly body?: unknown,
  ) {
    super(`${path} failed with ${String(status)} (${code})`, { cause });
    this.name = "ApiError";
  }
}

const isErrorBody = (value: unknown): value is ErrorBody =>
  typeof value === "object" && value !== null && "error" in value && typeof value.error === "string";

const readBody = async (response: Response, path: string): Promise<unknown> => {
  if (response.status === HTTP_STATUS.noContent) return undefined;
  try {
    return await response.json();
  } catch (error) {
    if (response.ok) throw new ApiError(ERROR_CODES.internal, response.status, path, error);
    return undefined;
  }
};

const send = async (path: string, init: RequestInit): Promise<Response> => {
  try {
    const headers = new Headers({ ...sessionHeaders(), ...Object.fromEntries(new Headers(init.headers)) });
    if (!headers.has("accept")) headers.set("accept", "application/json");
    const response = await fetch(path, { credentials: "same-origin", ...init, headers });
    if (response.status === HTTP_STATUS.unauthorized) checkConnection();
    return response;
  } catch (error) {
    // A read nobody waits for any more was let go by the page itself.
    if (init.signal?.aborted !== true) checkConnection();
    throw new ApiError(NETWORK_ERROR, 0, path, error);
  }
};

/** What a refused call is thrown as: the server's code and reason, with its whole answer. */
const refusalOf = (response: Response, path: string, answer: unknown): ApiError => {
  const said = isErrorBody(answer) ? answer : undefined;
  return new ApiError(said?.error ?? ERROR_CODES.internal, response.status, path, undefined, said?.detail, answer);
};

/** What a page words the refusal's reason from, when the server sent it. */
export const reasonWords = (error: ApiError): HealthWords | undefined => (isErrorBody(error.body) ? error.body.words : undefined);

/** Reads a JSON answer. A browser keeps six connections to one server, so a read nobody waits for any more is let go through `signal`. */
export const getJson = async <T>(path: string, signal?: AbortSignal): Promise<T> => {
  const response = await send(path, signal === undefined ? {} : { signal });
  const body = await readBody(response, path);
  if (!response.ok) throw refusalOf(response, path, body);
  return body as T;
};

/** Reads a text answer, such as a record's file. */
export const getText = async (path: string, signal?: AbortSignal): Promise<string> => {
  const response = await send(path, { headers: { accept: "text/*, application/json" }, ...(signal === undefined ? {} : { signal }) });
  if (!response.ok) throw refusalOf(response, path, await readBody(response, path));
  return response.text();
};

/** How the file at `src` answers a picture or a clip that did not show, by its first byte alone; null when the request itself failed. */
export const fileAnswer = async (src: string): Promise<Pick<Response, "ok" | "status"> | null> => {
  try {
    return await fetch(src, { credentials: "same-origin", headers: { ...sessionHeaders(), Range: "bytes=0-0" } });
  } catch {
    return null;
  }
};

/** Whether a call failed because the address, or what it names, is not there. */
export const isNotThere = (error: unknown): boolean => error instanceof ApiError && error.status === HTTP_STATUS.notFound;

/** Reads a JSON answer that an older core may not have; null when the address, or what it names, is not there. */
export const getJsonIfKnown = async <T>(path: string, signal?: AbortSignal): Promise<T | null> => {
  try {
    return await getJson<T>(path, signal);
  } catch (error) {
    if (isNotThere(error)) return null;
    throw error;
  }
};

/** Sends a body (JSON, or bytes with their own type) and reads the JSON answer; `headers` are sent with it. */
export const sendJson = async <T>(
  path: string,
  method: "PUT" | "POST" | "PATCH" | "DELETE",
  body?: unknown,
  type?: string,
  headers: Readonly<Record<string, string>> = {},
): Promise<T> => {
  const isBytes = body instanceof Blob;
  const init: RequestInit = { method, headers: { ...headers } };
  if (body !== undefined) {
    init.body = isBytes ? body : JSON.stringify(body);
    init.headers = { ...headers, "content-type": isBytes ? (type ?? body.type) : "application/json" };
  }
  const response = await send(path, init);
  const answer = await readBody(response, path);
  if (!response.ok) throw refusalOf(response, path, answer);
  noteUnsigned(answer);
  return answer as T;
};

/** The code of a failed call: the server's own for an `ApiError`, `internal` for anything else. */
export function errorCodeOf(error: unknown): ApiErrorCode {
  return error instanceof ApiError ? error.code : ERROR_CODES.internal;
}
