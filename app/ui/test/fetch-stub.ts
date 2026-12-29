import { vi } from "vitest";

/** One request as the stubbed fetch receives it: its path, its method, its JSON body parsed or its bytes as sent, and their type. */
export interface StubRequest {
  readonly url: string;
  readonly method: string;
  readonly body: unknown;
  readonly contentType: string | null;
  /** Every header the request carried. */
  readonly headers: Headers;
}

const urlOf = (input: RequestInfo | URL): string => {
  if (typeof input === "string") return input;
  return input instanceof URL ? input.href : input.url;
};

const bodyOf = (init: RequestInit | undefined): unknown => {
  if (init?.body === undefined || init.body === null) return undefined;
  if (init.body instanceof Blob) return init.body;
  if (typeof init.body !== "string") throw new Error("the stubbed fetch reads JSON bodies and bytes only");
  return JSON.parse(init.body);
};

/** Replaces the global fetch with one that answers each request with what `answer` returns for it. */
export const stubFetch = (answer: (request: StubRequest) => Response | Promise<Response>) => {
  const fetch = vi.fn((input: RequestInfo | URL, init?: RequestInit) =>
    Promise.resolve(answer({ url: urlOf(input), method: init?.method ?? "GET", body: bodyOf(init), contentType: new Headers(init?.headers).get("content-type"), headers: new Headers(init?.headers) })),
  );
  vi.stubGlobal("fetch", fetch);
  return fetch;
};

/** Holds every request with `method` back until the returned function is called, as a slow server does. */
export const holdRequests = (method: string): (() => void) => {
  let release: () => void = () => undefined;
  const held = new Promise<void>((resolve) => { release = resolve; });
  const answer = globalThis.fetch;
  vi.stubGlobal("fetch", async (...asked: Parameters<typeof fetch>) => {
    if (asked[1]?.method === method) await held;
    return answer(...asked);
  });
  return release;
};

/** Labels of no catalog, for a screen whose test is not about them. */
export const NO_LABELS = { priorities: [], tags: [] } as const;

/** Catalogs with nothing in them, for a screen whose test is not about them. */
export const NO_CATALOGS = { catalogs: [] } as const;

/** What a shift may do, for a screen whose test is not about it. */
export const NO_PERMISSIONS = { profile: "Recommended", permissions: [] } as const;
