import { createReactComponent, IconBrandOpenai } from "@tabler/icons-react";
import { accentOf, lettersOf } from "./host-look";

const Burst = createReactComponent("outline", "burst", "Burst", [["path", { d: "M15.4 12.0L21.6 12.0M14.9 13.7L19.1 16.1M13.7 14.9L16.8 20.3M12.0 15.4L12.0 20.2M10.3 14.9L7.2 20.3M9.1 13.7L4.9 16.1M8.6 12.0L2.4 12.0M9.1 10.3L4.9 7.9M10.3 9.1L7.2 3.7M12.0 8.6L12.0 3.8M13.7 9.1L16.8 3.7M14.9 10.3L19.1 7.9", key: "rays" }]]);
const Prism = createReactComponent("outline", "prism", "Prism", [
  ["path", { d: "M12 3l8 4.5v9l-8 4.5l-8 -4.5v-9z", key: "body" }],
  ["path", { d: "M4.5 7.8h15l-7.5 12.7v-8.3z", fill: "currentColor", key: "face" }],
]);
const Arch = createReactComponent("outline", "arch", "Arch", [["path", { d: "M4 20c4.5 0 4 -15 8 -15s3.5 15 8 15", key: "arch" }]]);

/** The shape an agent is known by. One without a shape shows its letters. */
const SHAPES: ReadonlyMap<string, typeof Burst> = new Map([
  ["claude", Burst],
  ["codex", IconBrandOpenai],
  ["cursor", Prism],
  ["antigravity", Arch],
]);

/** An agent as one small sign in its own colour. It says no name: what holds it does. */
export const HostMark = ({ host, size = 18 }: Readonly<{ host: string; size?: number }>) => {
  const Shape = SHAPES.get(host);
  const color = accentOf(host);
  if (Shape !== undefined) return <Shape size={size} style={{ color, flex: "none" }} aria-hidden data-host={host} />;
  return <span aria-hidden data-host={host} style={{ color, fontSize: size * 0.72, fontWeight: 700, lineHeight: `${String(size)}px` }}>{lettersOf(host)}</span>;
};
