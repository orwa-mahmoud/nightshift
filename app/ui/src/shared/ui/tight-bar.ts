import { createContext, useContext } from "react";

/** Marks the name of a view the bar has no room for; it is still read aloud, and shows on hover. */
export const NAME_AWAY = "data-name-away";

const TightBarContext = createContext(false);
export const TightBarProvider = TightBarContext.Provider;

/** Whether the bar is too narrow for the names of a page's views: all but the chosen one show as their icon. */
export const useIsBarTight = (): boolean => useContext(TightBarContext);
