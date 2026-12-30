import { classNames } from "@core/class-names";
import { useId } from "react";
import classes from "./brain.module.css";

/** The outline of the brain seen from its side, its front to the left. */
const LOBES = "M7.2 21.2C4.2 21.4 2 19.2 2.4 16.4C1.2 13.8 2.6 10.8 5.2 10C5.8 7 8.8 5.2 11.6 6C13.4 3.6 17 3.2 19.2 5C22 3.8 25.2 5.2 26.2 7.8C29.2 8.6 30.8 11.8 29.6 14.6C30.8 17.4 29.2 20.4 26.2 20.8C24.6 22 22.4 22.2 20.6 21.4C18.6 23.6 14.8 23.8 12.8 21.8C11 22.6 8.8 22.4 7.2 21.2Z";
/** The small brain at the back, under the lobes, and the stem. */
const LITTLE = "M20.2 22.6C22 23.4 25 23 26.8 21.6C28.4 23 27.6 25.8 25.2 26.4C22.8 27 20.4 25.4 20.2 22.6Z";
const STEM = "M16.4 23.4C17.6 23.4 18.8 23 19.6 22.4C19.6 24.6 20 26.8 20.8 28.6C19.8 29.2 18.6 29.2 17.8 28.8C17.6 27 17.2 25.2 16.4 23.4Z";
/** The folds between the lobes, which light runs along. */
const FOLDS = [
  "M16.2 5.6C15 7.6 17.6 9.4 16.4 11.6C15.4 13.4 17 14.8 16 16.6",
  "M5.6 17.6C8.4 15.6 11.2 18.6 14.2 17.2C17.4 15.8 19.6 18.8 23.4 16.8",
  "M6.4 11.6C8.4 10.4 9.8 12.4 11.6 11.2C12.8 10.4 12.4 8.8 13.4 8.2",
  "M20 7.6C19.2 9.6 21.4 10.4 20.8 12.4C20.4 13.8 21.6 14.4 23.2 13.8",
  "M24.6 9.4C24 10.8 25.6 11.6 27 11.4",
] as const;

/** A brain at thought: light runs along its folds. It stands still for a person who asked for less motion. `quiet` draws it in the colour of the words around it. */
export const Brain = ({ size, quiet = false }: Readonly<{ size: number; quiet?: boolean }>) => {
  const id = useId();
  const paint = (name: string): string => (quiet ? "currentColor" : `url(#${id}${name})`);
  return (
    <svg className={classNames(classes.brain, quiet ? classes.quiet : undefined)} width={size} height={size} viewBox="0 0 32 32" fill="none" strokeLinecap="round" strokeLinejoin="round" aria-hidden>
      {!quiet && (
        <defs>
          <radialGradient id={`${id}lobes`} cx="0.36" cy="0.2" r="0.95">
            <stop offset="0" stopColor="#fff4f7" />
            <stop offset="0.45" stopColor="#ffc2d4" />
            <stop offset="1" stopColor="#f283a8" />
          </radialGradient>
          <linearGradient id={`${id}under`} x1="0" y1="0" x2="0" y2="1">
            <stop offset="0" stopColor="#f58fb0" />
            <stop offset="1" stopColor="#d85f8b" />
          </linearGradient>
        </defs>
      )}
      <path className={classes.part} d={STEM} fill={paint("under")} />
      <path className={classes.part} d={LITTLE} fill={paint("under")} />
      <path className={classes.part} d={LOBES} fill={paint("lobes")} />
      {FOLDS.map((fold) => <path key={fold} className={classes.fold} d={fold} />)}
      {FOLDS.map((fold) => <path key={fold} className={classes.light} d={fold} pathLength={1} />)}
    </svg>
  );
};
