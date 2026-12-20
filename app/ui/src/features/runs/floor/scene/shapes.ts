import { CanvasTexture, CapsuleGeometry, CylinderGeometry, type Material, Mesh, MeshBasicMaterial, MeshStandardMaterial, type MeshStandardMaterialParameters, type Object3D, SphereGeometry, Sprite, SpriteMaterial, SRGBColorSpace } from "three";
import { RoundedBoxGeometry } from "three/examples/jsm/geometries/RoundedBoxGeometry.js";

const CORNER_STEPS = 3;
const AROUND = 24;

export type Solid = Mesh<RoundedBoxGeometry | CylinderGeometry | SphereGeometry | CapsuleGeometry, MeshStandardMaterial>;

const painted = (color: string, more: MeshStandardMaterialParameters = {}): MeshStandardMaterial => new MeshStandardMaterial({ color, roughness: 0.65, metalness: 0.02, ...more });

const solid = (geometry: Solid["geometry"], color: string, more?: MeshStandardMaterialParameters): Solid => {
  const mesh = new Mesh(geometry, painted(color, more));
  mesh.castShadow = true;
  mesh.receiveShadow = true;
  return mesh;
};

/** A box with soft edges. */
export const block = (width: number, height: number, depth: number, color: string, radius = 0.06, more?: MeshStandardMaterialParameters): Solid =>
  solid(new RoundedBoxGeometry(width, height, depth, CORNER_STEPS, Math.min(radius, width / 2, height / 2, depth / 2)), color, more);

/** A round post, a cup, a lamp's shade: a cylinder, wider at one end when asked. */
export const post = (top: number, bottom: number, height: number, color: string, more?: MeshStandardMaterialParameters): Solid => solid(new CylinderGeometry(top, bottom, height, AROUND), color, more);

export const ball = (radius: number, color: string, more?: MeshStandardMaterialParameters): Solid => solid(new SphereGeometry(radius, AROUND, AROUND / 2), color, more);

/** A body or an arm: a cylinder with round ends. */
export const capsule = (radius: number, length: number, color: string, more?: MeshStandardMaterialParameters): Solid => solid(new CapsuleGeometry(radius, length, 8, AROUND), color, more);

/** Puts a shape where it stands in its group, and hands it back. */
export const at = <T extends Object3D>(shape: T, x: number, y: number, z: number): T => {
  shape.position.set(x, y, z);
  return shape;
};

/** Names a part, so it can be found among the others. */
export const named = <T extends Object3D>(name: string, shape: T): T => {
  shape.name = name;
  return shape;
};

/** Narrows to a mesh with its declared geometry and material types; `instanceof` alone gives `any` for both. */
const isMesh = (node: Object3D): node is Mesh => node instanceof Mesh;

const letGo = (material: Material | Material[]): void => {
  for (const one of Array.isArray(material) ? material : [material]) {
    if (one instanceof MeshStandardMaterial || one instanceof MeshBasicMaterial) one.map?.dispose();
    one.dispose();
  }
};

/** Takes a part out of the scene and frees what it holds on the graphics card. */
export const discard = (root: Object3D): void => {
  root.removeFromParent();
  root.traverse((node) => {
    if (isMesh(node)) {
      node.geometry.dispose();
      letGo(node.material);
    }
    if (node instanceof Sprite) {
      node.material.map?.dispose();
      node.material.dispose();
    }
  });
};

/** A picture drawn once on a canvas; blank where a canvas cannot be drawn on. */
export const drawing = (width: number, height: number, draw: (context: CanvasRenderingContext2D) => void): CanvasTexture => {
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const context = canvas.getContext("2d");
  if (context !== null) draw(context);
  const texture = new CanvasTexture(canvas);
  texture.colorSpace = SRGBColorSpace;
  texture.anisotropy = 8;
  return texture;
};

/** A square drawing. */
export const picture = (size: number, draw: (context: CanvasRenderingContext2D, size: number) => void): CanvasTexture => drawing(size, size, (context) => { draw(context, size); });

/** Writes words on as many lines as fit, the last cut short; gives the lines written. */
export const writeLines = (context: CanvasRenderingContext2D, text: string, x: number, y: number, width: number, lineHeight: number, most: number): number => {
  const words = text.split(/\s+/).filter((word) => word !== "");
  const lines: string[] = [];
  let line = "";
  for (const word of words) {
    const longer = line === "" ? word : `${line} ${word}`;
    if (line !== "" && context.measureText(longer).width > width) {
      lines.push(line);
      line = word;
    } else line = longer;
  }
  if (line !== "") lines.push(line);
  const shown = lines.slice(0, most);
  shown.forEach((words_, index) => {
    const last = index === most - 1 && lines.length > most;
    context.fillText(last ? `${words_} …` : words_, x, y + index * lineHeight, width);
  });
  return shown.length;
};

/** A name that always faces the person, on a rounded label in its colour. */
export const nameTag = (text: string, color: string, height: number): Sprite => {
  const [width, tall] = [512, 96];
  const map = drawing(width, tall, (context) => {
    context.font = `700 50px ${FONT}`;
    const wide = Math.min(width - 4, context.measureText(text).width + 56);
    context.fillStyle = color;
    context.beginPath();
    context.roundRect((width - wide) / 2, 6, wide, tall - 12, (tall - 12) / 2);
    context.fill();
    context.fillStyle = "#ffffff";
    context.textAlign = "center";
    context.textBaseline = "middle";
    context.fillText(text, width / 2, tall / 2 + 3, width - 40);
  });
  const sprite = new Sprite(new SpriteMaterial({ map, transparent: true, depthWrite: false }));
  sprite.scale.set((height * width) / tall, height, 1);
  return sprite;
};

export const FONT = "'IBM Plex Sans', system-ui, sans-serif";

/** Words that always face the person, on a round badge when one is given its colour. */
export const badge = (text: string, color: string, behind: string | null, scale: number): Sprite => {
  const map = picture(128, (context, size) => {
    const middle = size / 2;
    if (behind !== null) {
      context.fillStyle = behind;
      context.beginPath();
      context.arc(middle, middle, middle - 4, 0, Math.PI * 2);
      context.fill();
    }
    context.fillStyle = color;
    context.font = `700 ${String(text.length > 2 ? 46 : 68)}px ${FONT}`;
    context.textAlign = "center";
    context.textBaseline = "middle";
    context.fillText(text, middle, middle + 4);
  });
  const sprite = new Sprite(new SpriteMaterial({ map, transparent: true, depthWrite: false }));
  sprite.scale.set(scale, scale, 1);
  return sprite;
};
