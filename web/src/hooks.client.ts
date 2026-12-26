import type { HandleClientError } from "@sveltejs/kit/hooks";
import { Refused } from "#lib/ask.ts";

/** No answer from the server, or a piece of the website did not come. Everything else is our fault. */
const isLost = (error: unknown) =>
  error instanceof Refused ||
  error instanceof DOMException ||
  /fetch|network|load|import/i.test(String(error));

export const handleError: HandleClientError = ({ error }) => {
  console.error(error);
  return { message: isLost(error) ? "lost" : "broken" };
};
