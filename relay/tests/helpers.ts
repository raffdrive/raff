import { env } from "cloudflare:workers";
import { base64url, exportPKCS8, generateKeyPair, SignJWT } from "jose";
import * as v from "valibot";
import { vi } from "vitest";
import relay from "../src/index.ts";

export const RELAY = "https://relay.example";
const HOUR = 60 * 60;
export const DAY = 24 * HOUR;

const appleKeys = await generateKeyPair("ES256", { extractable: true });
export const applePublicKey = appleKeys.publicKey;

/** The real store and limits, with keys that only exist for this test. */
export const testEnv: Env = {
  ...env,
  APPLE_KEY: await exportPKCS8(appleKeys.privateKey),
  APPLE_KEY_ID: "KEY",
  APPLE_TEAM: "TEAM",
  TICKET_KEY: randomBytes(32).toBase64(),
};

export async function ask(request: Request, changes: Partial<Env> = {}): Promise<Response> {
  const incoming = new Request<unknown, IncomingRequestCfProperties>(request);
  return relay.fetch(incoming, { ...testEnv, ...changes });
}

/** Stands in for Apple: remembers what it got, and answers what a test wants. */
export const apple = {
  requests: new Array<{ url: string; headers: Headers; body: string }>(),
  respond: (): Response => new Response(),

  reset() {
    apple.requests = [];
    apple.respond = () => new Response();
  },
  refuseWith(status: number, reason: string) {
    apple.respond = () => Response.json({ reason }, { status });
  },
  lastRequest() {
    const last = apple.requests.at(-1);
    if (!last) throw new Error("Apple got nothing");
    return last;
  },
};
vi.spyOn(globalThis, "fetch").mockImplementation(async (input, init) => {
  const request = new Request(input, init);
  apple.requests.push({
    url: request.url,
    headers: request.headers,
    body: await request.text(),
  });
  return apple.respond();
});

const SilentMessageSchema = v.object({
  aps: v.strictObject({ "content-available": v.literal(1) }),
  ticket: v.string(),
  secret: v.string(),
});

/** An iPhone with the app on it. Every one is new, so tests do not use up the limits of each other. */
export class IPhone {
  readonly deviceToken = randomBytes(32).toHex();
  readonly secret = randomBytes(16).toBase64({ alphabet: "base64url", omitPadding: true });

  requestTicket(raff: Raff, changes: object = {}, envChanges: Partial<Env> = {}) {
    const { deviceToken, secret } = this;
    const body = { deviceToken, secret, serverKey: raff.key, isSandbox: false, ...changes };
    return ask(post("/ticket", JSON.stringify(body)), envChanges);
  }

  /** Asks for a ticket, and reads it from the message that comes through Apple. */
  async getTicket(raff: Raff, changes: object = {}): Promise<string> {
    const response = await this.requestTicket(raff, changes);
    if (response.status !== 201) throw new Error(`No ticket: ${response.status}`);
    return this.readSilentMessage().ticket;
  }

  readSilentMessage() {
    return v.parse(SilentMessageSchema, JSON.parse(apple.lastRequest().body));
  }

  withdraw(ticket: string, secret = this.secret, changes: Partial<Env> = {}) {
    const headers = { authorization: `Bearer ${secret}` };
    return ask(new Request(`${RELAY}/${ticket}`, { method: "DELETE", headers }), changes);
  }
}

type Message = {
  body?: string | Uint8Array<ArrayBuffer>;
  headers?: Record<string, string>;
  env?: Partial<Env>;
};

/** A server with its own key, as for every web push. */
export class Raff {
  private constructor(
    readonly key: string,
    private readonly privateKey: CryptoKey,
  ) {}

  static async create(): Promise<Raff> {
    const { publicKey, privateKey } = await generateKeyPair("ES256", { extractable: true });
    const raw = await crypto.subtle.exportKey("raw", publicKey);
    if (!(raw instanceof ArrayBuffer)) throw new Error("Not a raw key");
    return new Raff(base64url.encode(new Uint8Array(raw)), privateKey);
  }

  async sign({ audience = RELAY, expiresAt = now() + 12 * HOUR } = {}): Promise<string> {
    const token = await new SignJWT()
      .setProtectedHeader({ alg: "ES256" })
      .setAudience(audience)
      .setExpirationTime(expiresAt)
      .sign(this.privateKey);
    return `vapid t=${token}, k=${this.key}`;
  }

  async send(ticket: string, { body = "locked", headers, env: changes }: Message = {}) {
    const request = post(`/${ticket}`, body, {
      authorization: await this.sign(),
      "content-encoding": "aes128gcm",
      ttl: String(DAY),
      ...headers,
    });
    return ask(request, changes);
  }
}

/** With the length of the body, as Cloudflare always adds it. */
function post(
  path: string,
  body: string | Uint8Array<ArrayBuffer>,
  headers: Record<string, string> = {},
): Request {
  const length = new Blob([body]).size;
  return new Request(RELAY + path, {
    method: "POST",
    headers: { "content-length": String(length), ...headers },
    body,
  });
}

export function randomBytes(count: number): Uint8Array<ArrayBuffer> {
  return crypto.getRandomValues(new Uint8Array(count));
}

export function now(): number {
  return Math.floor(Date.now() / 1000);
}
