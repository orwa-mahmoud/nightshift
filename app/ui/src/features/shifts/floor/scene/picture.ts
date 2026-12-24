import type { Vector3} from "three";
import { DirectionalLight, HemisphereLight, PCFShadowMap, PerspectiveCamera, Scene, WebGLRenderer } from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { Director } from "./director";
import type { Nameplate } from "./nameplate";
import { MATERIALS } from "./palette";
import { type FloorPick, FloorPointer } from "./picking";
import { arrange } from "./plates";
import { discard } from "./shapes";
import { type Sky, skyBackground } from "./sky";
import { FIELD_OF_VIEW, type Shown, type View, viewOf } from "./view";

const SHADOW_SIZE = 2048;
const SHADOW_BLUR = 3;

interface PictureParts {
  readonly container: HTMLElement;
  readonly reducedMotion: boolean;
  /** What of the floor there is to see just now. */
  readonly shown: () => Omit<Shown, "aspect">;
  readonly onPick: (pick: FloorPick) => void;
  /** The person took the view over while it followed the action. */
  readonly onManualCamera: () => void;
}

/** The picture of the floor: the canvas it is drawn on, the light of the sky, and the camera, which the person can turn. */
export class Picture {
  readonly scene = new Scene();
  readonly #renderer = new WebGLRenderer({ antialias: true, alpha: true });
  readonly #camera = new PerspectiveCamera(FIELD_OF_VIEW, 1, 0.1, 300);
  readonly #controls: OrbitControls;
  readonly #director: Director;
  readonly #pointer: FloorPointer;
  readonly #resize: ResizeObserver;
  /** The light of the sky from above, and what the floor gives back of it. */
  readonly #ambient = new HemisphereLight(0xffffff, MATERIALS.boards, 1);
  readonly #sun = new DirectionalLight(0xffffff, 1);
  /** Whether the camera goes along with the action. */
  #following = false;
  /** Whether the person has turned the view: it stays where they left it. */
  #moved = false;
  /** Whether a room has been on show, so the view goes on from there. */
  #opened = false;

  constructor(private readonly parts: PictureParts) {
    const { container, reducedMotion, onPick } = parts;
    this.#renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
    this.#renderer.shadowMap.enabled = true;
    this.#renderer.shadowMap.type = PCFShadowMap;
    container.appendChild(this.#renderer.domElement);
    this.#sun.castShadow = true;
    this.#sun.shadow.mapSize.set(SHADOW_SIZE, SHADOW_SIZE);
    this.#sun.shadow.bias = -0.0004;
    this.#sun.shadow.normalBias = 0.03;
    this.#sun.shadow.radius = SHADOW_BLUR;
    this.scene.add(this.#ambient, this.#sun, this.#sun.target);
    this.#controls = new OrbitControls(this.#camera, this.#renderer.domElement);
    this.#director = new Director(this.#controls);
    this.#controls.enableDamping = !reducedMotion;
    this.#controls.maxPolarAngle = Math.PI / 2.1;
    this.#controls.minDistance = 5;
    this.#pointer = new FloorPointer({ canvas: this.#renderer.domElement, scene: this.scene, camera: this.#camera, onPick, onTurn: () => { this.#turned(); } });
    this.#resize = new ResizeObserver(() => { this.#fit(); });
    this.#resize.observe(container);
    this.#fit();
  }

  /** Has the camera go along with the action, or back to the view of the room. */
  direct(on: boolean): void {
    if (this.#following && !on) this.#director.reset();
    this.#following = on && !this.parts.reducedMotion;
  }

  /** The view of the room follows how far out it is in use: at once for the first room, or with reduced motion. */
  frame(): void {
    this.#frameRoom();
    if (!this.#moved && (!this.#opened || this.parts.reducedMotion)) this.#openRoom();
    this.#opened = true;
  }

  /** Lights all of the room, and lets the person step back as far as shows it whole. */
  reach(): void {
    const { width, depth } = this.parts.shown().room;
    this.#controls.maxDistance = this.#view(depth / 2).distance * 1.8;
    const reach = Math.hypot(width, depth) / 2 + 2;
    this.#sun.position.set(-reach * 0.5, reach * 1.2, reach * 0.8);
    Object.assign(this.#sun.shadow.camera, { left: -reach, right: reach, top: reach, bottom: -reach, near: 0.5, far: reach * 4 });
    this.#sun.shadow.camera.updateProjectionMatrix();
  }

  /** Lights the floor with the sky of a moment. */
  light(sky: Sky): void {
    this.parts.container.style.background = skyBackground(sky);
    this.#ambient.color.copy(sky.above);
    this.#ambient.intensity = sky.ambient;
    this.#sun.color.copy(sky.light);
    this.#sun.intensity = sky.strength;
  }

  /** Moves the view along with a room that grew, so what stands there is seen to stay. */
  shift(by: Vector3): void {
    this.#camera.position.add(by);
    this.#controls.target.add(by);
  }

  /** Moves the camera on by one frame: to where the `action` is while it follows, else back to the room, unless the person holds or turned the view. */
  live(action: () => Iterable<Vector3>, passed: number): void {
    if (!this.#pointer.pressed && (this.#following || !this.#moved)) this.#director.follow(this.#following ? action() : [], passed, this.#camera.aspect);
  }

  /** Draws the floor as it stands, its nameplates clear of each other. `passed` is null where they go there at once. */
  draw(plates: readonly Nameplate[], passed: number | null): void {
    this.#controls.update();
    arrange(plates, this.#camera, this.parts.container.clientHeight, passed);
    this.#renderer.render(this.scene, this.#camera);
  }

  dispose(): void {
    this.#resize.disconnect();
    this.#pointer.dispose();
    this.#controls.dispose();
    discard(this.scene);
    this.#sun.dispose();
    this.#renderer.dispose();
    this.#renderer.domElement.remove();
  }

  #fit(): void {
    const { container } = this.parts;
    const width = Math.max(1, container.clientWidth);
    const height = Math.max(1, container.clientHeight);
    this.#renderer.setSize(width, height);
    this.#camera.aspect = width / height;
    this.#camera.updateProjectionMatrix();
    this.reach();
    if (!this.#moved) this.#openRoom();
  }

  #view(front: number): View {
    return viewOf({ ...this.parts.shown(), front, aspect: this.#camera.aspect });
  }

  #frameRoom(): void {
    const { eye, middle } = this.#view(this.parts.shown().front);
    this.#director.frame(eye, middle);
  }

  /** Goes to the view of the room at once. */
  #openRoom(): void {
    this.#frameRoom();
    this.#director.reset();
  }

  /** The person turned the view: it stays where they left it. */
  #turned(): void {
    this.#moved = true;
    if (this.#following) this.parts.onManualCamera();
    this.#following = false;
  }
}
