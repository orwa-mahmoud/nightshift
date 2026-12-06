import type { AppEvent } from "../../contracts/events.js";

export type EventSubscriber = (event: AppEvent) => void;

/** Fans one stream of app events out to every open screen. */
export class EventHub {
  readonly #subscribers = new Set<EventSubscriber>();

  subscribe(subscriber: EventSubscriber): () => void {
    this.#subscribers.add(subscriber);
    return () => {
      this.#subscribers.delete(subscriber);
    };
  }

  publish(event: AppEvent): void {
    for (const subscriber of this.#subscribers) subscriber(event);
  }

  get size(): number {
    return this.#subscribers.size;
  }
}
