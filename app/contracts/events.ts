/** Server-sent events the app streams to the screen. */
export const EVENT_TYPES = {
  projectsChanged: "projects-changed",
  recordsChanged: "records-changed",
} as const;

export type AppEvent =
  | { readonly type: typeof EVENT_TYPES.projectsChanged; readonly at: string }
  | {
      readonly type: typeof EVENT_TYPES.recordsChanged;
      readonly projectId: string;
      readonly paths: readonly string[];
      readonly at: string;
    };
