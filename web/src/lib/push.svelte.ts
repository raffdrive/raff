import { goto } from "$app/navigation";
import { noPush } from "#lib/api/index.ts";
import { choices } from "#lib/choices.svelte.ts";
import { signUp } from "#lib/signup.ts";

/** Messages on this device while Raff is not open. */
export const push = $state({
  /** The browser can do it. On an iPhone only after Raff is on the Home Screen, and never without https. */
  isPossible: "serviceWorker" in navigator && "PushManager" in window,
  /** Somebody said no to the browser. Only its settings can change that. */
  isForbidden: globalThis.Notification?.permission === "denied",
  isOn: false,
});

/** It cannot see the page, so it hears here which language to speak. */
const register = () => {
  const worker = `/service-worker.js?language=${document.documentElement.lang}`;
  return navigator.serviceWorker.register(worker, { type: "module" });
};

const go = ({ data }: MessageEvent<string>) => void goto(data);

/** Somebody pressed a message, and the service worker says where it leads. Gives back how to stop. */
export function followPresses() {
  navigator.serviceWorker?.addEventListener("message", go);
  return () => navigator.serviceWorker?.removeEventListener("message", go);
}

/** Who switched it on here. Whoever logs in after them did not. */
const MINE = "pushFor";

/** Once per visit: is it on, and does Raff still know this place? */
export async function lookAtPush(person: string) {
  if (!push.isPossible || localStorage.getItem(MINE) !== person) return;
  push.isOn = Notification.permission === "granted";
  if (push.isOn)
    await register()
      .then(signUp)
      .catch(() => undefined);
}

/** Asks the browser, which asks the person. Has to begin with a press, or browsers refuse. */
export async function switchOn(person: string) {
  const answer = await Notification.requestPermission();
  push.isForbidden = answer === "denied";
  if (answer !== "granted") return;
  await register();
  await signUp(await navigator.serviceWorker.ready);
  localStorage.setItem(MINE, person);
  choices.offerPush = false; // asked once
  push.isOn = true;
}

export async function switchOff() {
  await noPush();
  localStorage.removeItem(MINE);
  const known = await navigator.serviceWorker.getRegistration();
  await (await known?.pushManager.getSubscription())?.unsubscribe();
  push.isOn = false;
}
