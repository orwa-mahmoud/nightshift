import { vi } from "vitest";

/** One request as the stubbed fetch receives it: its path, its method and its JSON body, parsed. */
export interface StubRequest {
  readonly url: string;
  readonly method: string;
  readonly body: unknown;
}

const urlOf = (input: RequestInfo | URL): string => {
  if (typeof input === "string") return input;
  return input instanceof URL ? input.href : input.url;
};

const bodyOf = (init: RequestInit | undefined): unknown => {
  if (init?.body === undefined || init.body === null) return undefined;
  if (typeof init.body !== "string") throw new Error("the stubbed fetch reads JSON bodies only");
  return JSON.parse(init.body);
};

/** Replaces the global fetch with one that answers each request with what `answer` returns for it. */
export const stubFetch = (answer: (request: StubRequest) => Response | Promise<Response>) => {
  const fetch = vi.fn((input: RequestInfo | URL, init?: RequestInit) =>
    Promise.resolve(answer({ url: urlOf(input), method: init?.method ?? "GET", body: bodyOf(init) })),
  );
  vi.stubGlobal("fetch", fetch);
  return fetch;
};
