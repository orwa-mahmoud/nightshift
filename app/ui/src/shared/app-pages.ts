import { isAppPath } from "@shared/delegation/guidance";
import { createContext, useContext } from "react";

/** Whether an address leads to one of the app's own pages, as the app's routes answer it. */
export const AppPagesContext = createContext<(path: string) => boolean>(isAppPath);

/** Tells a page of the app from any other address that starts at the root, such as a file on this computer. */
export const useIsAppPage = (): ((path: string) => boolean) => useContext(AppPagesContext);
