import { useFailureText } from "../../api/failure";
import { type SettingsPlace, useSetRuleSetting } from "../rules";
import type { Save } from "./field";

/** Saves the setting `name` of a place from its field, and says how the last change went. */
export const useSaving = (projectId: string, place: SettingsPlace, name: string) => {
  const failure = useFailureText();
  const change = useSetRuleSetting(projectId, place);
  const save: Save = (value, saved) => { change.mutate({ name, value }, { onSuccess: () => { saved?.(); } }); };
  return {
    save,
    /** Takes the place's own value off. */
    reset: () => { change.mutate({ name, reset: true }); },
    isSaving: change.isPending,
    isSaved: change.isSuccess,
    /** Why the last change was refused, in the person's words. */
    refusal: change.error === null ? null : failure(change.error),
  };
};
