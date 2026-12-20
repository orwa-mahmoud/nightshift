import { Group } from "three";
import { MATERIALS } from "./palette";
import { at, named, post } from "./shapes";

/** An inspector's magnifying glass, drawn from the grip up. */
export const magnifier = (): Group => {
  const prop = named("magnifier", new Group());
  const rim = at(post(0.12, 0.12, 0.025, MATERIALS.metal), 0, 0.3, 0);
  const glass = at(post(0.1, 0.1, 0.03, "#cfeaf5", { transparent: true, opacity: 0.55 }), 0, 0.3, 0);
  rim.rotation.x = Math.PI / 2;
  glass.rotation.x = Math.PI / 2;
  prop.add(at(post(0.02, 0.026, 0.2, MATERIALS.woodDark), 0, 0.1, 0), rim, glass);
  return prop;
};
