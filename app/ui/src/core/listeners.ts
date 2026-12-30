/** Those who want to hear that something changed: they come and go, and are told together. */
export class Listeners {
  readonly #all = new Set<() => void>();

  /** Has `listener` told of every change, until the answered function is called. */
  readonly subscribe = (listener: () => void): (() => void) => {
    this.#all.add(listener);
    return () => { this.#all.delete(listener); };
  };

  readonly tell = (): void => {
    for (const listener of this.#all) listener();
  };
}
