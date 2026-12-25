import {
  askForPasskey,
  confirmWithPasskey,
  loginWithPasskey,
  preparePasskey,
  savePasskey,
} from "#lib/api/index.ts";

/** Browsers offer passkeys only over https, and on this very computer. Older ones lack a part. */
export const passkeysWork = () =>
  "parseRequestOptionsFromJSON" in (window.PublicKeyCredential ?? {});

/** Makes a passkey on this device, or on a phone or security key that the browser offers. */
export async function addPasskey() {
  const { publicKey } = (await preparePasskey()) as {
    publicKey: PublicKeyCredentialCreationOptionsJSON;
  };
  const made = await navigator.credentials.create({
    publicKey: PublicKeyCredential.parseCreationOptionsFromJSON(publicKey),
  });
  await savePasskey((made as PublicKeyCredential).toJSON());
}

async function show() {
  const { publicKey } = (await askForPasskey()) as {
    publicKey: PublicKeyCredentialRequestOptionsJSON;
  };
  const shown = await navigator.credentials.get({
    publicKey: PublicKeyCredential.parseRequestOptionsFromJSON(publicKey),
  });
  return (shown as PublicKeyCredential).toJSON();
}

export const logInWithPasskey = async () => loginWithPasskey(await show());
export const proveWithPasskey = async () => confirmWithPasskey(await show());
