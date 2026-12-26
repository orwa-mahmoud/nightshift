/** GET: how to start this app again. A page reads it while the app runs and shows it once the app has stopped. */
export const START_PATHS = {
  command: "/api/start-command",
} as const;

export interface StartCommandResponse {
  /** What a person types in a terminal. */
  readonly command: string;
}
