import { jwtVerify } from "jose";
import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";
import {
  apple,
  applePublicKey,
  ask,
  DAY,
  IPhone,
  now,
  Raff,
  randomBytes,
  RELAY,
  testEnv,
} from "./helpers.ts";

const raff = await Raff.create();
const stranger = await Raff.create();
const log = vi.spyOn(console, "error").mockImplementation(() => {});

let iphone: IPhone;
let ticket: string;

beforeEach(async () => {
  apple.reset();
  iphone = new IPhone();
  ticket = await iphone.getTicket(raff);
  apple.reset();
});

afterEach(() => {
  // Whatever happened, nobody can find out from the log whose iPhone it was.
  const written = JSON.stringify(log.mock.calls);
  expect(written).not.toContain(iphone.deviceToken);
  expect(written).not.toContain(ticket);
  vi.useRealTimers();
});

describe("a message", () => {
  test("reaches Apple as it is", async () => {
    const body = randomBytes(2900);
    expect((await raff.send(ticket, { body })).status).toBe(201);

    const request = apple.lastRequest();
    expect(request.url).toBe(`https://api.push.apple.com/3/device/${iphone.deviceToken}`);
    expect(request.headers.get("apns-topic")).toBe("app.raffdrive");
    expect(request.headers.get("apns-push-type")).toBe("alert");
    expect(request.headers.get("apns-priority")).toBe("10");
    const expiration = Number(request.headers.get("apns-expiration"));
    expect(Math.abs(expiration - now() - DAY)).toBeLessThan(5);

    expect(request.body.length).toBeLessThanOrEqual(4096);
    expect(JSON.parse(request.body)).toEqual({
      aps: {
        alert: { title: "Raff", "loc-key": "news_came" },
        sound: "default",
        "mutable-content": 1,
      },
      message: body.toBase64(),
    });
  });

  test("goes to the other place of Apple for an app from Xcode", async () => {
    const sandboxTicket = await iphone.getTicket(raff, { isSandbox: true });
    expect((await raff.send(sandboxTicket)).status).toBe(201);
    expect(apple.lastRequest().url).toMatch(/^https:\/\/api\.sandbox\.push\.apple\.com\//);
  });

  test("is signed as Apple wants it, and not each time anew", async () => {
    await Promise.all([raff.send(ticket), raff.send(ticket)]);
    const [first, second] = apple.requests.map(({ headers }) => headers.get("authorization"));
    expect(first).toBe(second);

    const token = first?.replace("bearer ", "") ?? "";
    const { payload, protectedHeader } = await jwtVerify(token, applePublicKey);
    expect(protectedHeader).toEqual({ alg: "ES256", kid: "KEY" });
    expect(payload.iss).toBe("TEAM");
    expect(Math.abs((payload.iat ?? 0) - now())).toBeLessThan(5);

    // Apple does not take one that is older than an hour.
    vi.useFakeTimers({ now: Date.now() + 41 * 60 * 1000, toFake: ["Date"] });
    await raff.send(ticket);
    expect(apple.lastRequest().headers.get("authorization")).not.toBe(first);
  });

  test.for([
    ["not locked", 400, { headers: { "content-encoding": "" } }],
    ["empty", 400, { body: "" }],
    ["too large", 413, { body: randomBytes(2901) }],
    ["without a length", 411, { headers: { "content-length": "" } }],
  ] as const)("is refused if it is %s", async ([, status, message]) => {
    expect((await raff.send(ticket, message)).status).toBe(status);
    expect(apple.requests).toEqual([]);
  });

  test.for([
    [410, "Unregistered", 410],
    [400, "BadDeviceToken", 410],
    [413, "PayloadTooLarge", 413],
    // Our own fault, so the message must not be lost for it.
    [403, "InvalidProviderToken", 503],
  ] as const)("Apple says %i %s, so the Raff hears %i", async ([status, reason, expected]) => {
    apple.refuseWith(status, reason);
    expect((await raff.send(ticket)).status).toBe(expected);
  });

  test("can come later if Apple cannot be reached, or talks nonsense", async () => {
    apple.respond = () => new Response("<html>", { status: 502 });
    expect((await raff.send(ticket)).status).toBe(503);
    apple.respond = () => {
      throw new Error("no network");
    };
    expect((await raff.send(ticket)).status).toBe(503);
  });
});

describe("only the Raff that the iPhone chose can send", () => {
  test("not somebody without a signature", async () => {
    for (const authorization of ["", "bearer abc", "vapid t=abc", `vapid k=${raff.key}`]) {
      expect((await raff.send(ticket, { headers: { authorization } })).status).toBe(401);
    }
    expect(apple.requests).toEqual([]);
  });

  test("not another Raff, even if it says that it is this one", async () => {
    expect((await stranger.send(ticket)).status).toBe(403);
    const authorization = (await stranger.sign()).replace(stranger.key, raff.key);
    expect((await stranger.send(ticket, { headers: { authorization } })).status).toBe(403);
    expect(apple.requests).toEqual([]);
  });

  test("not with a signature for somebody else, an old one, or one for ever", async () => {
    const signatures = [
      raff.sign({ audience: "https://fcm.googleapis.com" }),
      raff.sign({ expiresAt: now() - 1 }),
      raff.sign({ expiresAt: now() + 100 * DAY }),
    ];
    for (const authorization of await Promise.all(signatures)) {
      expect((await raff.send(ticket, { headers: { authorization } })).status).toBe(403);
    }
    expect(apple.requests).toEqual([]);
  });

  test("not with anything but a ticket", async () => {
    const wrong = ["somewhere", iphone.deviceToken, `${ticket}x`, `x${ticket}`, "%20", "a.b.c.d.e"];
    for (const path of wrong) {
      expect((await raff.send(path)).status).toBe(404);
    }
    expect(apple.requests).toEqual([]);
  });
});

describe("a ticket", () => {
  test("comes only through Apple, and shows nothing", async () => {
    const response = await iphone.requestTicket(raff);
    expect(await response.text()).toBe("On its way.\n");

    const { url, headers } = apple.lastRequest();
    expect(url).toContain(iphone.deviceToken);
    expect(headers.get("apns-push-type")).toBe("background");
    expect(headers.get("apns-priority")).toBe("5");
    expect(iphone.readSilentMessage().secret).toBe(iphone.secret);
  });

  test("does not say for which iPhone it is", () => {
    for (const part of ticket.split(".")) {
      const bytes = Uint8Array.fromBase64(part, { alphabet: "base64url" });
      expect(new TextDecoder().decode(bytes)).not.toContain(iphone.deviceToken);
    }
  });

  test.for([
    { deviceToken: "x" },
    { deviceToken: "../".repeat(30) },
    { serverKey: "abc" },
    { serverKey: "A".repeat(87) }, // as long as a key, but it is none
    { secret: "short" },
    { secret: undefined },
    { isSandbox: "yes" },
  ])("is not made for %j", async (wrong) => {
    expect((await iphone.requestTicket(raff, wrong)).status).toBe(400);
    expect(apple.requests).toEqual([]);
  });

  test("can only be withdrawn by its iPhone", async () => {
    expect((await iphone.withdraw(ticket, new IPhone().secret)).status).toBe(403);
    expect((await raff.send(ticket)).status).toBe(201);

    expect((await iphone.withdraw(ticket)).status).toBe(204);
    expect((await raff.send(ticket)).status).toBe(410);
    expect((await iphone.withdraw(ticket)).status).toBe(204);
    expect((await iphone.withdraw("somewhere")).status).toBe(404);
  });

  test("ends after a year", async () => {
    vi.useFakeTimers({ now: Date.now() + 364 * DAY * 1000, toFake: ["Date"] });
    expect((await raff.send(ticket)).status).toBe(201);
    vi.setSystemTime(Date.now() + 2 * DAY * 1000);
    expect((await raff.send(ticket)).status).toBe(404);
  });

  test("is worth nothing at a relay with another key", async () => {
    const env = { TICKET_KEY: randomBytes(32).toBase64() };
    expect((await raff.send(ticket, { env })).status).toBe(404);
  });
});

test("without the store, messages still come, and the app withdraws again later", async () => {
  vi.spyOn(testEnv.WITHDRAWN, "get").mockRejectedValue(new Error("down"));
  vi.spyOn(testEnv.WITHDRAWN, "put").mockRejectedValue(new Error("down"));
  expect((await raff.send(ticket)).status).toBe(201);
  expect((await iphone.withdraw(ticket)).status).toBe(503);
  vi.mocked(testEnv.WITHDRAWN.get).mockRestore();
  vi.mocked(testEnv.WITHDRAWN.put).mockRestore();
});

describe("limits", () => {
  // They count from one full minute to the next, so it must not end in the middle of a test.
  beforeEach(async () => {
    const secondsLeft = 60 - (now() % 60);
    if (secondsLeft <= 5) await scheduler.wait(secondsLeft * 1000);
    iphone = new IPhone();
  }, 10_000);

  test("five tickets a minute for one iPhone", async () => {
    for (let count = 1; count <= 5; count += 1) {
      expect((await iphone.requestTicket(raff)).status).toBe(201);
    }
    expect((await iphone.requestTicket(raff)).status).toBe(429);
    expect((await new IPhone().requestTicket(raff)).status).toBe(201);
  });

  test("sixty messages a minute for one iPhone", async () => {
    ticket = await iphone.getTicket(raff);
    const responses = await Promise.all(Array.from({ length: 61 }, () => raff.send(ticket)));
    expect(responses.filter(({ status }) => status === 429)).toHaveLength(1);
  });

  test.for([
    ["2001:db8::1", "2001:db8:0:0"],
    ["2001:db8:0:0:9::7", "2001:db8:0:0"],
    ["2001:db8:1:2:3:4:5:6", "2001:db8:1:2"],
    ["1.2.3.4", "1.2.3.4"],
  ] as const)("%s counts as %s", async ([ip, key]) => {
    const limit = vi.fn<RateLimit["limit"]>().mockResolvedValue({ success: false });
    const env = { PER_SENDER: { limit } };
    const headers = { "cf-connecting-ip": ip };
    expect((await raff.send(ticket, { headers, env })).status).toBe(429);
    expect(limit).toHaveBeenCalledWith({ key });
  });
});

test("there is nothing else here", async () => {
  expect((await ask(new Request(`${RELAY}/`))).status).toBe(200);
  expect((await ask(new Request(`${RELAY}/ticket`))).status).toBe(405);
  expect((await ask(new Request(`${RELAY}/${ticket}`))).status).toBe(405);
});
