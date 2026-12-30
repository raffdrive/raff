import { importPKCS8, SignJWT } from "jose";
import * as v from "valibot";

/** Apple takes a token for an hour, and refuses if there is a new one all the time. */
const TOKEN_LIFETIME_MS = 40 * 60 * 1000;

/** The app is gone from this iPhone, or it never was there. */
const GONE_REASONS = ["BadDeviceToken", "DeviceTokenNotForTopic", "ExpiredToken", "Unregistered"];

const AppleErrorSchema = v.object({ reason: v.string() });

type Device = { deviceToken: string; isSandbox: boolean };

type Notification = {
  /** A "background" one shows nothing, and only the app hears of it. */
  type: "alert" | "background";
  /** For how long Apple keeps trying. */
  lifetimeSeconds: number;
  payload: object;
};

type Result = "sent" | "gone" | "too large" | "failed";

export async function sendToApple(
  env: Env,
  { deviceToken, isSandbox }: Device,
  { type, lifetimeSeconds, payload }: Notification,
): Promise<Result> {
  const host = isSandbox ? "api.sandbox.push.apple.com" : "api.push.apple.com";
  const expiration = lifetimeSeconds === 0 ? 0 : Math.floor(Date.now() / 1000) + lifetimeSeconds;
  const headers = {
    authorization: `bearer ${await appleToken(env)}`,
    "apns-topic": env.APP,
    "apns-push-type": type,
    "apns-priority": type === "alert" ? "10" : "5", // Apple refuses 10 for the silent ones
    "apns-expiration": String(expiration),
  };

  let response: Response;
  try {
    response = await fetch(`https://${host}/3/device/${deviceToken}`, {
      method: "POST",
      headers,
      body: JSON.stringify(payload),
    });
  } catch {
    console.error("Apple cannot be reached");
    return "failed";
  }
  if (response.ok) return "sent";

  const reason = await reasonOf(response);
  if (GONE_REASONS.includes(reason)) return "gone";
  if (reason === "PayloadTooLarge") return "too large";
  // Something is wrong on our side. Never write down for which iPhone it was.
  console.error("Apple refused", response.status, reason);
  return "failed";
}

async function reasonOf(response: Response): Promise<string> {
  const body: unknown = await response.json().catch(() => undefined);
  const { success, output } = v.safeParse(AppleErrorSchema, body);
  return success ? output.reason : "unknown";
}

let lastToken: { text: string; madeAt: number } | undefined;

/** Tells Apple who we are. */
async function appleToken(env: Env): Promise<string> {
  if (lastToken && Date.now() - lastToken.madeAt < TOKEN_LIFETIME_MS) return lastToken.text;

  const text = await new SignJWT()
    .setProtectedHeader({ alg: "ES256", kid: env.APPLE_KEY_ID })
    .setIssuer(env.APPLE_TEAM)
    .setIssuedAt()
    .sign(await importPKCS8(env.APPLE_KEY, "ES256"));
  lastToken = { text, madeAt: Date.now() };
  return text;
}
