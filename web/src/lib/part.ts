import { updated } from "$app/state";

/**
 * Brings a part of Raff that is only loaded when somebody needs it. A phone that changes its
 * network loses what is on its way, so this asks again. After an update of Raff the old parts are
 * gone, and the page starts anew. While something is uploading, the browser asks before it does.
 */
export async function part<T>(load: () => Promise<T>, pauses = [300, 1500]): Promise<T> {
  try {
    return await load();
  } catch (error) {
    if (await updated.check()) location.reload();
    const [pause, ...later] = pauses;
    if (pause === undefined) throw error;
    await new Promise((go) => setTimeout(go, pause));
    return part(load, later);
  }
}
