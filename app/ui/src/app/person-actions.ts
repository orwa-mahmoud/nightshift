import { ACTION_KINDS } from "@contracts/catalog";
import type { PersonPatch } from "@contracts/settings";
import { textArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useUpdatePerson } from "@shared/settings/use-settings";

/** The action that sets the name on the person's records, their computer's or both. Records others read carry them, so the person is asked first. */
export const usePersonActions = (): void => {
  const { mutateAsync } = useUpdatePerson();
  useAction(
    () => ({
      descriptor: {
        key: "person.set",
        kind: ACTION_KINDS.write,
        description:
          "Set the name the person's own records carry, the name they give their computer, or both, for all their projects; only when they ask for it. Empty text takes a name off, and with none set their Git name is used.",
        arguments: {
          type: "object",
          properties: {
            name: { type: "string", description: "The person's name, as decisions, reviews, plan records and shift starts show it." },
            computer: { type: "string", description: "Their computer's name, shown after theirs, such as laptop." },
          },
          required: [],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const patch: PersonPatch = {
          ...(args.name === undefined ? {} : { name: textArgument(args.name) }),
          ...(args.computer === undefined ? {} : { computer: textArgument(args.computer) }),
        };
        if (Object.keys(patch).length === 0) throw new Error("give the person's name, their computer's or both");
        return mutateAsync(patch);
      },
    }),
    [mutateAsync],
  );
};
