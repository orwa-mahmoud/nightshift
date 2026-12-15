import { CanvasTexture, CapsuleGeometry, CylinderGeometry, Mesh, MeshStandardMaterial, type MeshStandardMaterialParameters, type Object3D, SphereGeometry, Sprite, SpriteMaterial, SRGBColorSpace } from "three";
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

/** A square picture drawn once on a canvas; blank where a canvas cannot be drawn on. */
export const picture = (size: number, draw: (context: CanvasRenderingContext2D, size: number) => void): CanvasTexture => {
  const canvas = document.createElement("canvas");
  canvas.width = size;
  canvas.height = size;
  const context = canvas.getContext("2d");
  if (context !== null) draw(context, size);
  const texture = new CanvasTexture(canvas);
  texture.colorSpace = SRGBColorSpace;
  return texture;
};

const FONT = "'IBM Plex Sans', system-ui, sans-serif";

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
