import type { ReactNode } from "react";
import classes from "./held-in-view.module.css";

/** What follows something long on a page and must not wait below it: in its own place, or at the window's end while that place is further down. A window's own buttons take `DialogFooter`. */
export const HeldInView = ({ children }: Readonly<{ children: ReactNode }>) => <div className={classes.held}>{children}</div>;
