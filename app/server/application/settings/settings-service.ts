import type { AppSettings, BackgroundImageType, SettingsPatch, SettingsResponse } from "../../../contracts/settings.js";
import { BACKGROUND_CHOICES } from "../../../contracts/settings.js";
import { applySettingsPatch, settingsFromStored } from "../../domain/settings.js";
import type { Logger } from "../ports.js";

export interface StoredImage {
  readonly bytes: Buffer;
  readonly type: BackgroundImageType;
}

/** Where the person's settings and their own background are kept. */
export interface SettingsStore {
  readSettings(): Promise<unknown>;
  writeSettings(settings: AppSettings): Promise<void>;
  readBackground(): Promise<StoredImage | undefined>;
  writeBackground(image: StoredImage): Promise<void>;
  removeBackground(): Promise<void>;
}

export class SettingsService {
  readonly #store: SettingsStore;
  readonly #logger: Logger;

  constructor(store: SettingsStore, logger: Logger) {
    this.#store = store;
    this.#logger = logger;
  }

  async read(): Promise<SettingsResponse> {
    const { settings, dropped } = settingsFromStored(await this.#store.readSettings());
    if (dropped.length > 0) this.#logger.warn({ dropped }, "stored settings had fields that are no longer valid; their defaults apply");
    return { settings, hasOwnBackground: (await this.#store.readBackground()) !== undefined };
  }

  async update(patch: SettingsPatch): Promise<SettingsResponse> {
    const current = await this.read();
    const settings = applySettingsPatch(current.settings, patch);
    await this.#store.writeSettings(settings);
    return { settings, hasOwnBackground: current.hasOwnBackground };
  }

  async background(): Promise<StoredImage | undefined> {
    return this.#store.readBackground();
  }

  async setBackground(image: StoredImage): Promise<SettingsResponse> {
    await this.#store.writeBackground(image);
    return this.update({ background: BACKGROUND_CHOICES.own });
  }

  async removeBackground(): Promise<SettingsResponse> {
    await this.#store.removeBackground();
    const current = await this.read();
    return current.settings.background === BACKGROUND_CHOICES.own ? this.update({ background: BACKGROUND_CHOICES.shipped }) : current;
  }
}
