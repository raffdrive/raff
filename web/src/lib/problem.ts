import { Refused } from "#lib/ask.ts";
import { m } from "#lib/paraglide/messages.js";

/** What to tell a person when something did not work: what happened, and what they can do. */
export function explain(error: Error): string {
  if (error instanceof DOMException && error.name !== "TimeoutError") {
    // Only passkeys end up here. The browser does not say more, on purpose.
    if (error.name === "InvalidStateError") return m.problem_passkey_known();
    return m.problem_passkey();
  }
  if (!(error instanceof Refused)) return m.problem_no_answer();
  if (error.status === 428) return m.problem_not_proved();
  if (error.status === 429) return m.problem_too_many_tries();
  if (error.status === 507) return m.upload_no_room();
  // With these two, Raff knows why: another server does not answer, or too many want the same.
  if (error.status >= 500 && ![502, 503].includes(error.status)) return m.problem_server();
  return error.message || m.problem_server();
}

/** What happened at the SSO. The server puts one of these words into the address. */
export function explainSso(word: string | null, onlySso = false): string | undefined {
  const words: Record<string, () => string> = {
    TooLate: m.sso_too_late,
    Refused: m.sso_refused,
    Broken: m.sso_broken,
    NotInvited: m.sso_not_invited,
    NoEmail: m.sso_no_email,
    EmailTaken: onlySso ? m.sso_email_taken_only : m.sso_email_taken,
    OtherPerson: m.sso_other_person,
  };
  return word ? (words[word] ?? m.sso_broken)() : undefined;
}
