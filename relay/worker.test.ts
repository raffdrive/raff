import { afterEach, expect, spyOn, test } from "bun:test";
import relay, { type Env } from "./worker";

const how = { name: "ECDSA", namedCurve: "P-256", hash: "SHA-256" };
const pair = await crypto.subtle.generateKey(how, true, ["sign", "verify"]);
const secret = Buffer.from(await crypto.subtle.exportKey("pkcs8", pair.privateKey)).toString(
  "base64",
);
const env: Env = {
  APPLE_KEY: `-----BEGIN PRIVATE KEY-----\n${secret}\n-----END PRIVATE KEY-----\n`,
  ...{ APPLE_KEY_ID: "KEY", APPLE_TEAM: "TEAM", APP: "app.raffdrive" },
};
const iphone = "0a".repeat(32);

/** What Apple got, and what it says. */
let got: { url: string; headers: Headers; body: { aps: object; m: string } }[] = [];
let says = () => new Response(null, { status: 200 });
spyOn(globalThis, "fetch").mockImplementation((async (url: string, it: RequestInit) => {
  got.push({ url, headers: new Headers(it.headers), body: JSON.parse(it.body as string) });
  return says();
}) as typeof fetch);
const log = spyOn(console, "error").mockImplementation(() => {});
afterEach(() => {
  got = [];
  says = () => new Response(null, { status: 200 });
});

const send = async (
  path = `/${iphone}`,
  body: BodyInit = "locked",
  more: object = {},
  its = env,
) => {
  const headers = { "content-encoding": "aes128gcm", ttl: "86400", ...more };
  return (
    await relay.fetch(
      new Request(`https://relay.example${path}`, { method: "POST", body, headers }),
      its,
    )
  ).status;
};
const refuse = (status: number, reason: string) =>
  (says = () => Response.json({ reason }, { status }));

test("hands a message over as it is", async () => {
  const bytes = new Uint8Array(2900).map((_, at) => at % 256);
  expect(await send(undefined, bytes)).toBe(201);
  const [one] = got;
  expect(one!.url).toBe(`https://api.push.apple.com/3/device/${iphone}`);
  expect(one!.headers.get("apns-topic")).toBe("app.raffdrive");
  expect(Number(one!.headers.get("apns-expiration"))).toBeGreaterThan(Date.now() / 1000 + 86_000);
  expect(new Uint8Array(Buffer.from(one!.body.m, "base64"))).toEqual(bytes);
  expect(JSON.stringify(one!.body).length).toBeLessThanOrEqual(4096);
});

test("apps for trying out have another place", async () => {
  expect(await send(`/test/${iphone}`)).toBe(201);
  expect(got[0]!.url).toStartWith("https://api.sandbox.push.apple.com/");
});

test("signs it in the way Apple asks for, and not each time anew", async () => {
  await Promise.all([send(), send()]);
  const [one, two] = got.map((it) => it.headers.get("authorization")!);
  expect(one).toBe(two!);
  const [head, about, name] = one!.replace("bearer ", "").split(".");
  const read = (text: string) => JSON.parse(Buffer.from(text, "base64url").toString());
  expect(read(head!)).toEqual({ alg: "ES256", kid: "KEY" });
  expect(read(about!).iss).toBe("TEAM");
  expect(Math.abs(read(about!).iat - Date.now() / 1000)).toBeLessThan(5);
  expect(
    await crypto.subtle.verify(
      how,
      pair.publicKey,
      Buffer.from(name!, "base64url"),
      Buffer.from(`${head}.${about}`),
    ),
  ).toBe(true);
});

test("takes nothing else", async () => {
  expect(await send("/somewhere")).toBe(404);
  expect(await send(`/${iphone}/../../x`)).toBe(404);
  expect(await send(undefined, "open", { "content-encoding": "" })).toBe(400);
  expect(await send(undefined, "")).toBe(400);
  expect(await send(undefined, new Uint8Array(2901))).toBe(413);
  expect((await relay.fetch(new Request(`https://relay.example/${iphone}`), env)).status).toBe(405);
  const full = { limit: async () => ({ success: false }) };
  expect(await send(undefined, "locked", {}, { ...env, PER_IPHONE: full })).toBe(429);
  expect(await send(undefined, "locked", {}, { ...env, PER_SENDER: full })).toBe(429);
  expect(got).toEqual([]);
});

test("says what a Raff can do about it", async () => {
  refuse(410, "Unregistered");
  expect(await send()).toBe(410);
  refuse(400, "BadDeviceToken");
  expect(await send()).toBe(410);
  refuse(413, "PayloadTooLarge");
  expect(await send()).toBe(413);
  // Our own fault. The message must not be lost for it.
  refuse(403, "InvalidProviderToken");
  expect(await send()).toBe(503);
  says = () => {
    throw new Error("no network");
  };
  expect(await send()).toBe(503);
});

test("never writes down whose iPhone it is", () => {
  expect(log.mock.calls.length).toBeGreaterThan(0);
  expect(JSON.stringify(log.mock.calls)).not.toContain(iphone);
});
