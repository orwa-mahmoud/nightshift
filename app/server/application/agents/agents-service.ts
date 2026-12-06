import type { AgentInfo, AgentsResponse } from "../../../contracts/agents.js";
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
  /** `ns hosts`, parsed; empty when the plugin is not installed anywhere yet. */
  readHosts(): Promise<HostFacts[]>;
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

/**
 * The agents on the computer: what `ns hosts` reports, how each is connected, and the Nightshift
 * plugin in each. API keys live in the keychain and leave it only as the environment of that
 * agent's own CLI.
 */
export class AgentsService {
  readonly #ports: AgentPorts;

  constructor(ports: AgentPorts) {
    this.#ports = ports;
  }

  async list(): Promise<AgentsResponse> {
    const facts = await this.#ports.readHosts();
    const keychainAvailable = this.#ports.keychainAvailable();
    const agents = await Promise.all(
      KNOWN_HOSTS.map(async (host): Promise<AgentInfo> => {
        const fact = facts.find((candidate) => candidate.host === host);
        const plugin = await this.#ports.pluginOf(host);
        const hasKey = keychainAvailable && this.#ports.readKey(host) !== null;
        const signedIn = fact?.signedIn ?? SIGN_IN_STATES.unknown;
        return {
          host,
          cli: fact?.cli ?? host,
          installed: fact?.installed ?? false,
          version: fact?.version ?? null,
          signedIn,
          connection: hasKey ? CONNECTIONS.apiKey : signedIn === SIGN_IN_STATES.yes ? CONNECTIONS.subscription : CONNECTIONS.none,
          models: fact?.models ?? [],
          plugin: {
            installed: plugin.installed,
            version: plugin.version,
            compatible: plugin.installed && plugin.version !== null && versionAtLeast(plugin.version, PLUGIN_COMPATIBLE_FROM),
            installable: this.#ports.canInstallPlugin(host),
          },
          takesApiKey: AGENT_GUIDES[host].keyVariable !== null,
          guideUrl: AGENT_GUIDES[host].guideUrl,
        };
      }),
    );
    return { agents, keychainAvailable };
  }

  async installPlugin(host: string): Promise<AgentsResponse> {
    const known = this.#host(host);
    if (!this.#ports.canInstallPlugin(known)) throw new AgentRequestError(`the app cannot install the plugin into ${known}; follow its guide`);
    const current = await this.#ports.pluginOf(known);
    await this.#ports.installPlugin(known, current.installed);
    return this.list();
  }

  async saveKey(host: string, key: string): Promise<AgentsResponse> {
    const known = this.#host(host);
    if (AGENT_GUIDES[known].keyVariable === null) throw new AgentRequestError(`${known} does not take an API key through the app`);
    if (!this.#ports.keychainAvailable()) throw new AgentRequestError("this computer has no keychain the app can use, so it cannot keep an API key");
    const trimmed = key.trim();
    if (!KEY_SHAPE.test(trimmed)) throw new AgentRequestError("an API key is one line of 8 to 512 characters with no spaces");
    this.#ports.saveKey(known, trimmed);
    return this.list();
  }

  async removeKey(host: string): Promise<AgentsResponse> {
    const known = this.#host(host);
    if (this.#ports.keychainAvailable()) this.#ports.removeKey(known);
    return this.list();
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
