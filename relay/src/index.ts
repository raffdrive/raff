import { sendToApple } from "./apple.ts";
import { isSignedBy, readSignature } from "./signature.ts";
import { isWithdrawn, openTicket, readTicketRequest, sealTicket, withdraw } from "./ticket.ts";

/** Apple takes 4096 bytes. As Base64 a message gets a third longer, and something stands around it. */
const MAX_BODY_BYTES = 2900;
const MAX_LIFETIME_SECONDS = 28 * 24 * 60 * 60;

/** Hands messages for iPhones over to Apple. How it works, and why, is in README.md. */
export default {
  async fetch(request, env): Promise<Response> {
    const { pathname, origin } = new URL(request.url);
    if (pathname === "/") {
      return answer(200, "This hands messages of Raff over to Apple. It cannot read them.");
    }

    const sender = senderOf(request);
    if (await isOverLimit(env.PER_SENDER, sender)) return answer(429, "Too many.");

    // Before anybody reads it, so that nobody can fill the memory. Cloudflare makes sure that the length is true.
    if (request.method === "POST") {
      const length = request.headers.get("content-length");
      if (!length) return answer(411, "How long is it?");
      if (Number(length) > MAX_BODY_BYTES) return answer(413, "Too large.");
    }

    if (pathname === "/ticket") {
      if (request.method !== "POST") return answer(405, "Only POST.");
      return createTicket(request, env, sender);
    }

    const ticket = pathname.slice(1);
    switch (request.method) {
      case "POST":
        return deliverMessage(request, env, ticket, origin);
      case "DELETE":
        return withdrawTicket(request, env, ticket);
      default:
        return answer(405, "Only POST and DELETE.");
    }
  },
} satisfies ExportedHandler<Env>;

/**
 * An iPhone asks for a ticket for its Raff. The answer does not contain it: the ticket goes through Apple, so that
 * only the iPhone itself can get it.
 */
async function createTicket(request: Request, env: Env, sender: string): Promise<Response> {
  const ticket = await readTicketRequest(request);
  if (!ticket) return answer(400, "That is no iPhone with a Raff.");

  if (await isOverLimit(env.TICKETS, `${sender} ${ticket.deviceToken}`)) {
    return answer(429, "Too many.");
  }

  const result = await sendToApple(env, ticket, {
    type: "background",
    lifetimeSeconds: 60,
    payload: {
      aps: { "content-available": 1 },
      ticket: await sealTicket(ticket, env.TICKET_KEY),
      secret: ticket.secret,
    },
  });
  return answerFor(result);
}

/** A Raff sends a message to the iPhone that gave it this ticket. */
async function deliverMessage(
  request: Request,
  env: Env,
  sealedTicket: string,
  origin: string,
): Promise<Response> {
  const ticket = await openTicket(sealedTicket, env.TICKET_KEY);
  if (!ticket) return answer(404, "There is no such place.");

  const signature = readSignature(request.headers.get("authorization"));
  if (!signature) return answer(401, "Not signed (RFC 8292).");
  if (signature.key !== ticket.serverKey || !(await isSignedBy(signature, origin))) {
    return answer(403, "This iPhone gets messages from another Raff.");
  }

  if (await isWithdrawn(ticket, env.WITHDRAWN)) return answer(410, "Gone.");

  if (request.headers.get("content-encoding") !== "aes128gcm") {
    return answer(400, "Only locked messages (RFC 8291).");
  }
  const message = await request.bytes();
  if (message.length === 0) return answer(400, "Nothing in it.");

  if (await isOverLimit(env.PER_IPHONE, ticket.deviceToken)) return answer(429, "Too many.");

  const result = await sendToApple(env, ticket, {
    type: "alert",
    lifetimeSeconds: lifetimeOf(request),
    payload: {
      aps: {
        // This shows if the iPhone cannot open the message. Otherwise the app writes something better.
        alert: { title: "Raff", "loc-key": "news_came" },
        sound: "default",
        "mutable-content": 1,
      },
      message: message.toBase64(),
    },
  });
  return answerFor(result);
}

/** The iPhone does not want messages with this ticket any more. Only the iPhone knows the secret in it. */
async function withdrawTicket(request: Request, env: Env, sealedTicket: string): Promise<Response> {
  const ticket = await openTicket(sealedTicket, env.TICKET_KEY);
  if (!ticket) return answer(404, "There is no such place.");
  if (request.headers.get("authorization") !== `Bearer ${ticket.secret}`) {
    return answer(403, "Not yours.");
  }

  try {
    await withdraw(ticket, env.WITHDRAWN);
  } catch {
    return answer(503, "Not now."); // the app tries again
  }
  return new Response(null, { status: 204 });
}

function answerFor(result: Awaited<ReturnType<typeof sendToApple>>): Response {
  switch (result) {
    case "sent":
      return answer(201, "On its way.");
    case "gone":
      return answer(410, "Gone.");
    case "too large":
      return answer(413, "Too large.");
    case "failed":
      return answer(503, "Not now.");
  }
}

function answer(status: number, text: string): Response {
  return new Response(`${text}\n`, { status });
}

/** For how long Apple keeps trying, if the iPhone is off (RFC 8030). */
function lifetimeOf(request: Request): number {
  const seconds = Number(request.headers.get("ttl"));
  if (!Number.isInteger(seconds) || seconds < 0) return 0;
  return Math.min(seconds, MAX_LIFETIME_SECONDS);
}

async function isOverLimit(limit: RateLimit, key: string): Promise<boolean> {
  const { success } = await limit.limit({ key });
  return !success;
}

/** The IP address. With IPv6 everybody has billions of them, so there only the network counts: the first half. */
function senderOf(request: Request): string {
  const ip = request.headers.get("cf-connecting-ip") ?? "";
  if (!ip.includes(":")) return ip;

  // "2001:db8::1" is short for "2001:db8:0:0:0:0:0:1".
  const [before = "", after = ""] = ip.split("::");
  const start = before.split(":");
  const end = after.split(":");
  const zeros = Array<string>(Math.max(0, 8 - start.length - end.length)).fill("0");
  return [...start, ...zeros, ...end].slice(0, 4).join(":");
}
