import type { SsoButton } from "#lib/api/index.ts";
import { Refused } from "#lib/ask.ts";
import { m } from "#lib/texts.ts";

/** What to tell a person when something did not work, if they do not know it: what they can do. */
export function explain(error: Error): string {
  if (error instanceof DOMException && error.name !== "TimeoutError") {
    // Only passkeys end up here. The browser does not say more, on purpose.
    if (error.name === "InvalidStateError") return m.problem_passkey_known();
    return m.problem_passkey();
  }
  if (!(error instanceof Refused)) return m.problem_no_answer();
  // They were asked whether it is them, and closed the question.
  if (error.status === 428) return "";
  if (error.status === 429) return m.problem_too_many_tries();
  if (error.status === 507) return m.upload_no_room();
  // With these two, Raff knows why: another server does not answer, or too many want the same.
  if (error.status >= 500 && ![502, 503].includes(error.status)) return m.problem_server();
  return error.message || m.problem_server();
}

/** What happened at the SSO. The server puts one of these words into the address, and which SSO. */
export function explainSso(
  { searchParams }: { searchParams: Pick<URLSearchParams, "get"> },
  { sso, onlySso }: { sso: SsoButton[]; onlySso: boolean },
): string | undefined {
  const word = searchParams.get("problem");
  const name = sso.find(({ id }) => id === searchParams.get("sso"))?.name ?? m.sso();
  const words: Record<string, () => string> = {
    TooLate: m.sso_too_late,
    Refused: m.sso_refused,
    Silent: () => m.sso_silent({ name }),
    Broken: () => m.sso_broken({ name }),
    NotInvited: m.sso_not_invited,
    NoEmail: m.sso_no_email,
    EmailTaken: onlySso ? m.sso_email_taken_only : m.sso_email_taken,
    OtherPerson: m.sso_other_person,
  };
  return word ? (words[word] ?? words.Broken!)() : undefined;
}
