import { EncryptJWT, errors, jwtDecrypt } from "jose";
import * as v from "valibot";
import { importServerKey } from "./signature.ts";

/** The app asks for a new one every 30 days. This is for iPhones where nobody opens it for a long time. */
const TICKET_LIFETIME = "365 days";
/** Cloudflare does not keep anything for less. */
const MIN_KV_SECONDS = 60;

const TicketSchema = v.object({
  /** The address of an iPhone, from Apple. */
  deviceToken: v.pipe(v.string(), v.regex(/^[0-9a-f]{64,200}$/)),
  /** An app that comes straight from Xcode has its messages at another place of Apple. */
  isSandbox: v.boolean(),
  /** The public key of the only Raff that may send, as in RFC 8292. */
  serverKey: v.pipe(v.string(), v.regex(/^[\w-]{87}$/)),
  /** Made by the iPhone, and only it knows it. With it, it can withdraw the ticket. */
  secret: v.pipe(v.string(), v.regex(/^[\w-]{22,64}$/)),
});
const OpenTicketSchema = v.object({ ...TicketSchema.entries, exp: v.number() });

export type Ticket = v.InferOutput<typeof TicketSchema>;
export type OpenTicket = v.InferOutput<typeof OpenTicketSchema>;

export async function readTicketRequest(request: Request): Promise<Ticket | undefined> {
  const body: unknown = await request.json().catch(() => undefined);
  const { success, output } = v.safeParse(TicketSchema, body);
  if (!success) return undefined;

  const isKey = await importServerKey(output.serverKey).then(
    () => true,
    () => false,
  );
  return isKey ? output : undefined;
}

/** Nobody but this relay can look inside, so a Raff never learns the address of the iPhone. */
export async function sealTicket(ticket: Ticket, ticketKey: string): Promise<string> {
  return new EncryptJWT(ticket)
    .setProtectedHeader({ alg: "dir", enc: "A256GCM" })
    .setExpirationTime(TICKET_LIFETIME)
    .encrypt(Uint8Array.fromBase64(ticketKey));
}

/** Nothing if we did not make it, or if it is too old. */
export async function openTicket(
  sealed: string,
  ticketKey: string,
): Promise<OpenTicket | undefined> {
  try {
    const { payload } = await jwtDecrypt(sealed, Uint8Array.fromBase64(ticketKey), {
      keyManagementAlgorithms: ["dir"],
      contentEncryptionAlgorithms: ["A256GCM"],
    });
    const { success, output } = v.safeParse(OpenTicketSchema, payload);
    return success ? output : undefined;
  } catch (error) {
    if (error instanceof errors.JOSEError) return undefined;
    throw error;
  }
}

export async function withdraw(ticket: OpenTicket, withdrawn: KVNamespace): Promise<void> {
  const secondsLeft = ticket.exp - Date.now() / 1000;
  if (secondsLeft <= MIN_KV_SECONDS || (await isWithdrawn(ticket, withdrawn))) return;
  await withdrawn.put(ticket.secret, "", { expiration: ticket.exp });
}

export async function isWithdrawn(ticket: OpenTicket, withdrawn: KVNamespace): Promise<boolean> {
  // If that cannot be read, rather one message too many than none.
  const entry = await withdrawn.get(ticket.secret).catch(() => null);
  return entry !== null;
}
