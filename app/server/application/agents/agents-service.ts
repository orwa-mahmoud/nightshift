import type { AgentInfo, AgentsOverview, Connection, SignInState } from "../../../contracts/agents.js";
import { AGENT_GUIDES, CONNECTIONS, PLUGIN_COMPATIBLE_FROM, SIGN_IN_STATES } from "../../../contracts/agents.js";
import type { ChatHost } from "../../../contracts/chat.js";
import { CHAT_HOSTS } from "../../../contracts/chat.js";
import { type HostFacts, versionAtLeast } from "../../domain/agents/hosts-output.js";

/** What each agent has of the Nightshift plugin, read the agent's own way. */
export interface PluginReport {
  readonly installed: boolean;
  readonly version: string | null;
}

export interface AgentPorts {
  /** `ns hosts <host>`, parsed; null when the plugin is not installed anywhere yet. */
  readHost(host: ChatHost): Promise<HostFacts | null>;
  pluginOf(host: ChatHost): Promise<PluginReport>;
  /** Whether the app can install or update the plugin through this agent's own command. */
  canInstallPlugin(host: ChatHost): boolean;
  installPlugin(host: ChatHost, update: boolean): Promise<void>;
  keychainAvailable(): boolean;
  readKey(host: ChatHost): string | null;
  saveKey(host: ChatHost, key: string): void;
  removeKey(host: ChatHost): void;
}

export class AgentRequestError extends Error {
  constructor(message: string) {
    super(message);
    this.name = "AgentRequestError";
  }
}

const KNOWN_HOSTS = Object.values(CHAT_HOSTS);
const isKnownHost = (value: string): value is ChatHost => (KNOWN_HOSTS as string[]).includes(value);
/** A key is one line of printable text; anything else is refused before it reaches the keychain. */
const KEY_SHAPE = /^[\x21-\x7e]{8,512}$/;

/** How the agent's CLI reaches its model: a saved key wins over a signed-in subscription. */
const connectionOf = (hasKey: boolean, signedIn: SignInState): Connection => {
  if (hasKey) return CONNECTIONS.apiKey;
  return signedIn === SIGN_IN_STATES.yes ? CONNECTIONS.subscription : CONNECTIONS.none;
};

/**
 * The agents on the computer: what `ns hosts` reports, how each is connected, and the Nightshift
 * plugin in each. Each agent is read on its own, so a slow CLI holds back only its own answer.
 * API keys live in the keychain and leave it only as the environment of that agent's own CLI.
 */
export class AgentsService {
  readonly #ports: AgentPorts;

  constructor(ports: AgentPorts) {
    this.#ports = ports;
  }

  overview(): AgentsOverview {
    return { hosts: KNOWN_HOSTS, keychainAvailable: this.#ports.keychainAvailable() };
  }

  async agent(host: string): Promise<AgentInfo> {
    const known = this.#host(host);
    const [fact, plugin] = await Promise.all([this.#ports.readHost(known), this.#ports.pluginOf(known)]);
    const hasKey = this.#ports.keychainAvailable() && this.#ports.readKey(known) !== null;
    const signedIn = fact?.signedIn ?? SIGN_IN_STATES.unknown;
    return {
      host: known,
      cli: fact?.cli ?? known,
      installed: fact?.installed ?? false,
      version: fact?.version ?? null,
      signedIn,
      connection: connectionOf(hasKey, signedIn),
      models: fact?.models ?? [],
      plugin: {
        installed: plugin.installed,
        version: plugin.version,
        compatible: plugin.installed && plugin.version !== null && versionAtLeast(plugin.version, PLUGIN_COMPATIBLE_FROM),
        installable: this.#ports.canInstallPlugin(known),
      },
      takesApiKey: AGENT_GUIDES[known].keyVariable !== null,
      guideUrl: AGENT_GUIDES[known].guideUrl,
    };
  }

  async installPlugin(host: string): Promise<AgentInfo> {
    const known = this.#host(host);
    if (!this.#ports.canInstallPlugin(known)) throw new AgentRequestError(`the app cannot install the plugin into ${known}; follow its guide`);
    const current = await this.#ports.pluginOf(known);
    await this.#ports.installPlugin(known, current.installed);
    return this.agent(known);
  }

  async saveKey(host: string, key: string): Promise<AgentInfo> {
    const known = this.#host(host);
    if (AGENT_GUIDES[known].keyVariable === null) throw new AgentRequestError(`${known} does not take an API key through the app`);
    if (!this.#ports.keychainAvailable()) throw new AgentRequestError("this computer has no keychain the app can use, so it cannot keep an API key");
    const trimmed = key.trim();
    if (!KEY_SHAPE.test(trimmed)) throw new AgentRequestError("an API key is one line of 8 to 512 characters with no spaces");
    this.#ports.saveKey(known, trimmed);
    return this.agent(known);
  }

  async removeKey(host: string): Promise<AgentInfo> {
    const known = this.#host(host);
    if (this.#ports.keychainAvailable()) this.#ports.removeKey(known);
    return this.agent(known);
  }

  /** The environment an agent's CLI starts with: its own key, when one is saved, and nothing else. */
  environmentFor(host: ChatHost): Readonly<Record<string, string>> {
    const variable = AGENT_GUIDES[host].keyVariable;
    if (variable === null || !this.#ports.keychainAvailable()) return {};
    const key = this.#ports.readKey(host);
    return key === null ? {} : { [variable]: key };
  }

  #host(host: string): ChatHost {
    if (!isKnownHost(host)) throw new AgentRequestError(`no agent called ${host}`);
    return host;
  }
}
