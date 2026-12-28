import { Color, type Group } from "three";
import { MATERIALS } from "./palette";
import { at, ball, block, post } from "./shapes";

const SHELL = { roughness: 0.35 } as const;

/** Each agent's head has its own shape and crown, so two are told apart before their names are read. */
const LOOKS: Readonly<Record<string, (head: Group, color: string) => void>> = {
  claude: (head, color) => {
    head.add(block(0.52, 0.42, 0.44, MATERIALS.shell, 0.2, SHELL));
    // A sprout of two leaves.
    head.add(at(post(0.014, 0.014, 0.14, color), 0, 0.27, 0));
    for (const side of [-1, 1]) {
      const leaf = at(ball(0.075, color), side * 0.07, 0.36, 0);
      leaf.scale.set(1, 0.45, 0.6);
      leaf.rotation.z = side * 0.5;
      head.add(leaf);
    }
  },
  codex: (head, color) => {
    head.add(block(0.5, 0.42, 0.42, MATERIALS.shell, 0.07, SHELL));
    // Headphones.
    head.add(at(block(0.6, 0.05, 0.09, color, 0.024), 0, 0.25, 0));
    for (const side of [-1, 1]) head.add(at(block(0.05, 0.26, 0.09, color, 0.024), side * 0.285, 0.13, 0), at(block(0.09, 0.22, 0.2, color, 0.04), side * 0.285, 0, 0));
  },
  cursor: (head, color) => {
    head.add(block(0.5, 0.4, 0.42, MATERIALS.shell, 0.12, SHELL));
    // Two pointed ears.
    for (const side of [-1, 1]) {
      const ear = at(post(0.002, 0.1, 0.22, color), side * 0.17, 0.29, 0);
      ear.rotation.z = side * -0.18;
      head.add(ear);
    }
  },
  antigravity: (head, color) => {
    // Round from the front, and shallow enough for the visor to cover it.
    const skull = ball(0.27, MATERIALS.shell, SHELL);
    skull.scale.setZ(0.88);
    head.add(skull);
    // A ring that floats over it.
    head.add(at(post(0.2, 0.2, 0.035, color, { emissive: new Color(color), emissiveIntensity: 0.4 }), 0, 0.33, 0));
  },
};

const plainLook = (head: Group, color: string): void => {
  head.add(block(0.5, 0.4, 0.42, MATERIALS.shell, 0.16, SHELL));
  head.add(at(post(0.012, 0.012, 0.14, MATERIALS.metal), 0, 0.26, 0), at(ball(0.045, color, { emissive: new Color(color), emissiveIntensity: 0.6 }), 0, 0.35, 0));
};

/** Gives a head the look of its host, or a plain one. */
export const dressHead = (head: Group, host: string, color: string): void => { (LOOKS[host] ?? plainLook)(head, color); };
