import type { SignedIn } from "@contracts/api";
import { API_PATHS, AUTH } from "@contracts/api";

/**
 * Where this browser keeps what it signed in with: the storage of the page's own address, which no page
 * on another port can read and the browser sends nowhere by itself.
 */
const KEPT = "nightshift:session";

const isSignedIn = (value: unknown): value is SignedIn =>
  typeof value === "object" && value !== null && "session" in value && typeof value.session === "string" && "pass" in value && typeof value.pass === "string";

/** Read each time, since another tab may have signed in again meanwhile. */
const kept = (): SignedIn | null => {
  const text = localStorage.getItem(KEPT);
  if (text === null) return null;
  const value: unknown = JSON.parse(text);
  return isSignedIn(value) ? value : null;
};

/** Hears that another tab of this browser signed in, with the link of the app's latest start. */
export const onSignedIn = (heard: () => void): void => {
  window.addEventListener("storage", (event) => { if (event.key === KEPT && event.newValue !== null) heard(); });
};

/** What every call to the app's own server carries. */
export const sessionHeaders = (): Readonly<Record<string, string>> => {
  const session = kept();
  return session === null ? {} : { [AUTH.sessionHeader]: session.session };
};

/** The address of something the browser loads by itself, without headers: an image, a record's file, the live stream. */
export const withPass = (path: string): string => {
  const session = kept();
  const join = path.includes("?") ? "&" : "?";
  return session === null ? path : `${path}${join}${AUTH.passParam}=${encodeURIComponent(session.pass)}`;
};

/**
 * Trades the code in the page's address for a session, and takes the code out of the address bar and the
 * history. A code that is used or of an earlier start changes nothing: a browser that is signed in stays
 * so, and any other is told by the first call it makes.
 */
export const signIn = async (): Promise<void> => {
  const address = new URL(window.location.href);
  const code = address.searchParams.get(AUTH.codeParam);
  if (code === null) return;
  address.searchParams.delete(AUTH.codeParam);
  window.history.replaceState(window.history.state, "", `${address.pathname}${address.search}${address.hash}`);
  const response = await fetch(API_PATHS.signIn, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ code }) });
  if (!response.ok) return;
  const session: unknown = await response.json();
  if (isSignedIn(session)) localStorage.setItem(KEPT, JSON.stringify(session));
};
