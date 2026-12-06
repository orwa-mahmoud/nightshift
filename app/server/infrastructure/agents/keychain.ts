import { Entry } from "@napi-rs/keyring";
import type { Logger } from "../../application/ports.js";

/** The keychain service name every saved key is filed under. */
export const KEYCHAIN_SERVICE = "nightshift-agents";
const PROBE_ACCOUNT = "keychain-check";

/** The operating system's keychain: macOS Keychain, Windows Credential Manager, the Linux secret service. */
export const keychain = (logger: Logger) => {
  let available: boolean | undefined;
  return {
    available(): boolean {
      if (available !== undefined) return available;
      try {
        new Entry(KEYCHAIN_SERVICE, PROBE_ACCOUNT).getPassword();
        available = true;
      } catch (error) {
        // No keychain is running (a headless Linux, for one); keys are refused with that reason.
        logger.warn({ err: error }, "no keychain is available, so the app will not keep API keys");
        available = false;
      }
      return available;
    },
    read(account: string): string | null {
      return new Entry(KEYCHAIN_SERVICE, account).getPassword() ?? null;
    },
    save(account: string, secret: string): void {
      new Entry(KEYCHAIN_SERVICE, account).setPassword(secret);
    },
    remove(account: string): void {
      new Entry(KEYCHAIN_SERVICE, account).deletePassword();
    },
  };
};
