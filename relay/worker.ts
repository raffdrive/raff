// Hands messages for iPhones over to Apple. Only whoever makes an app may do that, with a key that nobody else
// can have. So everybody's Raff sends them here, and this signs them. They are locked on the way (RFC 8291):
// only the iPhone can read them. This keeps nothing, and writes nothing down.

export type Env = {
  /** From developer.apple.com: the key itself (.p8), its ID, and the ID of the team. */
  APPLE_KEY: string;
  APPLE_KEY_ID: string;
  APPLE_TEAM: string;
  APP: string;
  /** So that one that went wild cannot spoil it for the others. */
  PER_IPHONE?: Limit;
  PER_SENDER?: Limit;
};

type Limit = { limit(what: { key: string }): Promise<{ success: boolean }> };

/** Apple takes 4096 bytes, and a message gets a third longer on its way there. */
const LARGEST = 2900;
const DAY = 86_400;

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    const { pathname } = new URL(request.url);
    if (pathname === "/")
      return say(200, "This hands messages of Raff over to Apple. It cannot read them.");
    // An app that comes straight from Xcode has its messages at another place of Apple.
    const [, test, iphone] = pathname.match(/^(\/test)?\/([0-9a-f]{64,200})$/) ?? [];
    if (!iphone) return say(404, "There is no such place.");
    if (request.method !== "POST") return say(405, "Only POST.");
    if (request.headers.get("content-encoding") !== "aes128gcm")
      return say(400, "Only locked messages (RFC 8291).");
    if (Number(request.headers.get("content-length")) > LARGEST) return say(413, "Too large.");
    const message = new Uint8Array(await request.arrayBuffer());
    if (message.length === 0) return say(400, "Nothing in it.");
    if (message.length > LARGEST) return say(413, "Too large.");
    // Apple slows us down if somebody makes up addresses. With IPv6 a sender has a whole street of them.
    const sender = (request.headers.get("cf-connecting-ip") ?? "").split(":").slice(0, 4).join(":");
    const isFine = async (limit: Limit | undefined, key: string) =>
      !limit || (await limit.limit({ key })).success;
    if (!(await isFine(env.PER_SENDER, sender)) || !(await isFine(env.PER_IPHONE, iphone)))
      return say(429, "Too many.");

    const seconds = Math.min(Math.max(Number(request.headers.get("ttl")) || 0, 0), 28 * DAY);
    const answer = await fetch(
      `https://api${test ? ".sandbox" : ""}.push.apple.com/3/device/${iphone}`,
      {
        method: "POST",
        headers: {
          authorization: `bearer ${await signed(env)}`,
          "apns-topic": env.APP,
          "apns-push-type": "alert",
          "apns-priority": "10",
          "apns-expiration": String(seconds && now() + seconds),
        },
        body: JSON.stringify({
          // What stands there if the iPhone cannot open it. Otherwise the app writes something better.
          aps: {
            alert: { title: "Raff", "loc-key": "news_came" },
            sound: "default",
            "mutable-content": 1,
          },
          m: btoa(String.fromCharCode(...message)),
        }),
      },
    ).catch(() => undefined);

    if (answer?.ok) return say(201, "On its way.");
    const why =
      ((await answer?.json().catch(() => undefined)) as { reason?: string } | undefined)?.reason ??
      "";
    // The app is gone from this iPhone, or it never was there.
    if (["BadDeviceToken", "DeviceTokenNotForTopic", "Unregistered", "ExpiredToken"].includes(why))
      return say(410, "Gone.");
    if (why === "PayloadTooLarge") return say(413, "Too large.");
    // Whatever else it is, whoever sent this can do nothing about it. They try it again later.
    console.error("Apple said", answer?.status, why);
    return say(503, "Not now.");
  },
};

const say = (status: number, text: string) => new Response(`${text}\n`, { status });
const now = () => Math.floor(Date.now() / 1000);
const url64 = (bytes: Uint8Array | string) =>
  btoa(typeof bytes === "string" ? bytes : String.fromCharCode(...bytes))
    .replaceAll("+", "-")
    .replaceAll("/", "_")
    .replaceAll("=", "");

let last: { env: Env; at: number; text: Promise<string> } | undefined;

/** Says to Apple who we are. It counts for an hour, and Apple does not like it if there is a new one all the time. */
function signed(env: Env): Promise<string> {
  if (last?.env.APPLE_KEY !== env.APPLE_KEY || now() - last.at > 40 * 60) {
    last = { env, at: now(), text: sign(env, now()) };
    last.text.catch(() => (last = undefined));
  }
  return last.text;
}

async function sign(env: Env, at: number): Promise<string> {
  const bytes = Uint8Array.from(atob(env.APPLE_KEY.replaceAll(/-----.*?-----|\s/g, "")), (it) =>
    it.charCodeAt(0),
  );
  const how = { name: "ECDSA", namedCurve: "P-256", hash: "SHA-256" };
  const key = await crypto.subtle.importKey("pkcs8", bytes, how, false, ["sign"]);
  const head = url64(JSON.stringify({ alg: "ES256", kid: env.APPLE_KEY_ID }));
  const text = `${head}.${url64(JSON.stringify({ iss: env.APPLE_TEAM, iat: at }))}`;
  return `${text}.${url64(new Uint8Array(await crypto.subtle.sign(how, key, new TextEncoder().encode(text))))}`;
}
