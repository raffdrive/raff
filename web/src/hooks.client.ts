import type { HandleClientError } from "@sveltejs/kit/hooks";
import { pageBroke } from "#lib/api/index.ts";
import { Refused } from "#lib/ask.ts";
import { loadTexts } from "#lib/texts.ts";

const texts = loadTexts(document.documentElement.lang);
export const init = () => texts;

/** No answer from the server, or a piece of the website did not come. Everything else is our fault. */
const isLost = (error: unknown) =>
  error instanceof Refused ||
  error instanceof DOMException ||
  /fetch|network|load|import/i.test(String(error));

/** Whoever runs Raff finds it in the log of the server. */
function report(error: unknown) {
  const why = error instanceof Error ? `${error.message}\n${error.stack}` : String(error);
  const broken = { page: location.pathname, why: why.slice(0, 1000) };
  void pageBroke(broken, { keepalive: true }).catch(() => undefined);
}

export const handleError: HandleClientError = ({ error, kind }) => {
  if (kind !== "unknown") return; // there is no such page, and nothing is broken
  console.error(error);
  if (isLost(error)) return { message: "lost" };
  report(error);
  return { message: "broken" };
};
