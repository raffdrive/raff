// Shows news on this device while Raff is not open. It does nothing else: no page and no file goes
// through it. The browser starts it only after somebody switched messages on.
import { hrefOf, textOf, titleOf, type Told } from "#lib/words.ts";
import { signUp } from "#lib/signup.ts";
import { m } from "#lib/texts.ts";

const worker = self as unknown as ServiceWorkerGlobalScope;

// A service worker cannot load anything later, so it brings all languages.
const all = import.meta.glob<typeof m>("../lib/paraglide/messages/[a-z]*.js", { eager: true });
const language = new URL(location.href).searchParams.get("language") ?? "en";
Object.assign(m, all[`../lib/paraglide/messages/${language}.js`]);

// A new version takes over at once. There is nothing old that it could disturb.
worker.addEventListener("install", () => void worker.skipWaiting());

worker.addEventListener("push", (event) => {
  const news: Told = event.data?.json();
  const shown = worker.registration.showNotification(titleOf(news), {
    body: textOf(news),
    tag: news.id, // one that comes twice is shown once
    icon: "/icon-192.png",
    badge: "/badge.png",
    data: hrefOf(news),
  });
  event.waitUntil(shown);
});

worker.addEventListener("notificationclick", (event) => {
  event.notification.close();
  event.waitUntil(open(event.notification.data));
});

/** In a tab that is already open, if there is one. */
async function open(href: string) {
  const tabs = await worker.clients.matchAll({ type: "window", includeUncontrolled: true });
  const tab = tabs.find(({ url }) => !/^\/(login|invited|s)\b/.test(new URL(url).pathname));
  if (!tab) return void (await worker.clients.openWindow(href));
  await tab.focus();
  // The page goes there by itself. Loading it anew would stop its uploads.
  // oxlint-disable-next-line unicorn/require-post-message-target-origin -- a client has none
  tab.postMessage(href);
}

// The push service of the browser gave this device another place.
worker.addEventListener("pushsubscriptionchange", (event) => {
  (event as ExtendableEvent).waitUntil(signUp(worker.registration, true));
});
