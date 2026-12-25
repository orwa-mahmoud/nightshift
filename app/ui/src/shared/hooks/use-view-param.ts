import { useAddressParams } from "./use-address-params";

/**
 * The view a page shows, kept in the address under `param` so a reload or a shared link opens the
 * same one. The first allowed view is the default and leaves the address clean. `within` names a
 * parameter that says where in a view to open; it goes when the person shows another view.
 */
export const useViewParam = <V extends string>(param: string, allowed: readonly V[], within?: string): readonly [V, (view: V) => void] => {
  const [params, setParams] = useAddressParams();
  const asked = params.get(param);
  const fallback = allowed[0];
  if (fallback === undefined) throw new Error(`the ${param} view has no views to choose from`);
  const view = allowed.find((candidate) => candidate === asked) ?? fallback;
  const show = (next: V) => {
    setParams(
      (current) => {
        const updated = new URLSearchParams(current);
        if (next === fallback) updated.delete(param);
        else updated.set(param, next);
        if (within !== undefined) updated.delete(within);
        return updated;
      },
      { replace: true },
    );
  };
  return [view, show] as const;
};
