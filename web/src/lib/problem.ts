import { m } from "#lib/paraglide/messages.js";

type Problem = Error & { status?: number; info?: { message?: string } };

/** What to tell a person when something did not work: what happened, and what they can do. */
export function explain(error: Problem): string {
  if (error.status === undefined) return m.problem_no_answer();
  if (error.status === 429) return m.problem_too_many_tries();
  if (error.status >= 500) return m.problem_server();
  return error.info?.message ?? m.problem_server();
}
