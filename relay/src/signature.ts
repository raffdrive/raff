import { base64url, errors, jwtVerify } from "jose";

/** RFC 8292 allows a day. A minute more, because clocks differ. */
const MAX_LIFETIME_SECONDS = 24 * 60 * 60 + 60;

/** How a server shows who it is, for every web push (RFC 8292, "VAPID"). */
export type Signature = {
  token: string;
  /** Its public key. Anybody can make one, so it only means something if it is the one we expect. */
  key: string;
};

/** Reads `vapid t=<token>, k=<key>`. */
export function readSignature(authorization: string | null): Signature | undefined {
  const match = /^vapid t=([\w.-]+), ?k=([\w-]+)=*$/i.exec(authorization ?? "");
  const [, token, key] = match ?? [];
  return token && key ? { token, key } : undefined;
}

/** Whether the owner of the key made this signature, for us, and not long ago. */
export async function isSignedBy({ token, key }: Signature, audience: string): Promise<boolean> {
  try {
    const { payload } = await jwtVerify(token, await importServerKey(key), {
      algorithms: ["ES256"],
      audience,
      requiredClaims: ["exp"],
    });
    const { exp = Infinity } = payload;
    return exp <= Date.now() / 1000 + MAX_LIFETIME_SECONDS;
  } catch (error) {
    if (error instanceof errors.JOSEError) return false;
    throw error;
  }
}

/** Fails if it is no public key. */
export async function importServerKey(key: string): Promise<CryptoKey> {
  const algorithm = { name: "ECDSA", namedCurve: "P-256" };
  return crypto.subtle.importKey("raw", base64url.decode(key), algorithm, false, ["verify"]);
}
