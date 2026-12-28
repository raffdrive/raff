// The page and the service worker both need this, so it is small and asks the server by itself.

const letters = (bytes: ArrayBuffer | null) =>
  btoa(String.fromCharCode(...new Uint8Array(bytes ?? new ArrayBuffer(0))))
    .replaceAll("+", "-")
    .replaceAll("/", "_")
    .replaceAll("=", "");

/**
 * This browser gets messages from now on, and Raff knows where to send them. With `isAgain` only if
 * it did before: whoever logged in here meanwhile may not want any.
 */
export async function signUp({ pushManager }: ServiceWorkerRegistration, isAgain = false) {
  const answer = await fetch("/api/news/push");
  if (!answer.ok) throw new Error(String(answer.status));
  const { key, endpoint }: { key: string; endpoint: string | null } = await answer.json();
  if (isAgain && !endpoint) return;
  let place = await pushManager.getSubscription();
  // Made for another Raff, or before this one lost its key.
  if (place && letters(place.options.applicationServerKey) !== key) {
    await place.unsubscribe();
    place = null;
  }
  place ??= await pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: key });
  if (place.endpoint === endpoint) return;
  const saved = await fetch("/api/news/push", {
    method: "PUT",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({
      endpoint: place.endpoint,
      key: letters(place.getKey("p256dh")),
      auth: letters(place.getKey("auth")),
    }),
  });
  if (!saved.ok) throw new Error((await saved.json()).message);
}
