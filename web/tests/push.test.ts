import { expect } from "@playwright/test";
import { checkScreen, goTo, newPerson, test } from "./screens.ts";

// The browser of the tests has no push service behind it. So the place where messages go is made up,
// and the test itself delivers two.
test("messages on this device", async ({ browser }) => {
  const { page } = await newPerson(browser);
  const context = page.context();
  await page.addInitScript(() => {
    // Without a screen the browser always says no.
    Object.defineProperty(Notification, "permission", { get: () => "granted" });
    Notification.requestPermission = async () => "granted";
    const point =
      "BLn9b-VR0ca83knDNZ32dCHGyjJp-1riX9ZTN40MqV8K_LpQmLqxC_DoHvqvFXO_nGdAB4W9dogZb_sM-uV4JbY";
    const bytes = Uint8Array.from(atob(point.replaceAll("-", "+").replaceAll("_", "/")), (letter) =>
      letter.charCodeAt(0),
    );
    PushManager.prototype.subscribe = async () =>
      ({
        endpoint: "https://push.example.invalid/one",
        getKey: (name: string) => (name === "p256dh" ? bytes : new Uint8Array(16)).buffer,
      }) as unknown as PushSubscription;
  });
  await page.goto("/");

  // The list offers it once.
  await goTo(page, "Settings");
  const onThisDevice = page.getByRole("checkbox", { name: /^On this device/ });
  await expect(onThisDevice).not.toBeChecked();
  await page.goto("/notifications");
  const offer = page.getByText("Turn on notifications on this device");
  await expect(offer).toBeVisible();
  await checkScreen(page);
  await page.getByRole("button", { name: "Switch on" }).click();
  await expect(offer).toHaveCount(0);
  const place = async () => (await (await page.request.get("/api/news/push")).json()).endpoint;
  await expect(page.getByRole("alert").filter({ hasText: /./ })).toHaveCount(0);
  await expect.poll(place).toBe("https://push.example.invalid/one");

  // One comes.
  const cdp = await context.newCDPSession(page);
  const worker = new Promise<string>((found) =>
    cdp.on("ServiceWorker.workerRegistrationUpdated", ({ registrations: [one] }) => {
      if (one) found(one.registrationId);
    }),
  );
  await cdp.send("ServiceWorker.enable");
  const news = { id: "1", kind: "shared", by: "Ida", name: "Trip", item: "abc", isFolder: true };
  const deliver = async (data: object) =>
    cdp.send("ServiceWorker.deliverPushMessage", {
      origin: new URL(page.url()).origin,
      registrationId: await worker,
      data: JSON.stringify(data),
    });
  // Without a screen the browser shows nothing, so the test writes down what it would show.
  const [background] = context.serviceWorkers();
  await background!.evaluate(() => {
    const shown: object[] = [];
    Object.assign(self, { shown });
    ServiceWorkerRegistration.prototype.showNotification = async (title, about) =>
      void shown.push({ title, body: about?.body, data: about?.data });
  });
  const shown = () => background!.evaluate(() => (self as unknown as { shown: object[] }).shown);
  await deliver({ ...news, others: 0 });
  await deliver({ ...news, others: 2 });
  await expect.poll(shown).toEqual([
    { title: "Ida shared “Trip” with you", data: "/folder/abc" },
    { title: "Ida shared 3 files and folders with you", data: "/notifications" },
  ]);

  // A press leads there without loading the page anew: it may be uploading.
  await page.evaluate(() => Object.assign(window, { isSame: true }));
  await background!.evaluate(() => {
    // Only a real press may bring a page to the front.
    const { WindowClient } = self as unknown as { WindowClient: { prototype: object } };
    Object.assign(WindowClient.prototype, { focus: async () => undefined });
    const notification = { close: () => undefined, data: "/recent" };
    const press = Object.assign(new Event("notificationclick"), { notification, waitUntil() {} });
    self.dispatchEvent(press);
  });
  await expect(page).toHaveURL(/recent$/);
  expect(await page.evaluate(() => "isSame" in window)).toBe(true);

  await goTo(page, "Settings");
  await expect(onThisDevice).toBeChecked();
  await checkScreen(page);
  await onThisDevice.uncheck();
  await expect.poll(place).toBeNull();
});
