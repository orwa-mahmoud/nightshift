import type { ActionDescriptor, ArgumentSchema } from "../../../contracts/catalog.js";

export interface SessionTool {
  readonly descriptor: ActionDescriptor;
  /** Arguments the session fills in itself, such as its own project. */
  readonly bound: Readonly<Record<string, string>>;
  /** The schema the agent sees, without the bound arguments. */
  readonly schema: ArgumentSchema;
}

const withoutArgument = (schema: ArgumentSchema, name: string): ArgumentSchema => ({
  ...schema,
  properties: Object.fromEntries(Object.entries(schema.properties).filter(([key]) => key !== name)),
  required: schema.required.filter((key) => key !== name),
});

/**
 * The catalog actions a session may call. The assistant gets every action. A project session gets
 * them with the project argument bound to its own project, so it cannot act on another one.
 */
export const sessionTools = (descriptors: readonly ActionDescriptor[], projectId: string | null): SessionTool[] =>
  descriptors.map((descriptor) => {
    if (projectId === null || descriptor.projectArgument === undefined) return { descriptor, bound: {}, schema: descriptor.arguments };
    return {
      descriptor,
      bound: { [descriptor.projectArgument]: projectId },
      schema: withoutArgument(descriptor.arguments, descriptor.projectArgument),
    };
  });
