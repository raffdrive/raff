# Log in, SSO and email

People log in with a password, a passkey, an authenticator app, or the SSO of your home or company. An admin invites them: Admin, People.

## Log in with your SSO

Admin, Server, "Add an SSO". Copy the redirect URL shown there into your SSO. Then enter your SSO's issuer URL, a client ID, and one of these:

- **Client secret.** The best choice if your SSO gives you one. Raff uses PKCE as well, by itself.
- **PKCE.** For an SSO that gives you no secret, for example an app of the type "PKCE" in Zitadel or a "public" client elsewhere.

For people both are the same, and how long they stay logged in is up to Raff, not to the SSO.

| SSO | Its address |
| --- | --- |
| Kanidm | `https://idm.example.com/oauth2/openid/raff` |
| Keycloak | `https://sso.example.com/realms/NAME` |
| Authentik | `https://sso.example.com/application/o/raff/` |
| Zitadel | `https://sso.example.com`, with no path. Create a "Web" app using "PKCE" or "Code" |
| Google | `https://accounts.google.com` |
| Any other | Its issuer URL (must support OpenID Connect) |

**SSO only.** Admin, Server, "SSO only" switches off passwords, authenticator apps and passkeys for everybody. Whoever has not connected the SSO yet needs a new link from an admin.

**In a file instead.** All of this also works as environment variables, for example in `.env`. A new Raff then needs no password at all, not even for the setup:

```sh
RAFF__SSO__ADDRESS=https://idm.example.com/oauth2/openid/raff
RAFF__SSO__CLIENT_ID=raff
RAFF__SSO__CLIENT_SECRET=...  # without this line: PKCE
RAFF__SSO__NAME=Kanidm        # what the button says
RAFF__SSO__NEW_PEOPLE=true    # everybody there gets an account, without an invitation
RAFF__SSO__ONLY=true          # no passwords, authenticator apps or passkeys
```

Set the redirect URL in your SSO to your Raff URL plus `/api/sso/callback`. Values set here appear read-only in the browser. If you remove a line, the last value stays and an admin can edit it again.

Does your SSO use a private CA certificate? Mount it under `volumes` for `raff` in `compose.yaml` (for example `./ca.pem:/ca.pem:ro`) and set `SSL_CERT_FILE=/ca.pem` in `.env`. This replaces the system CA bundle for all outbound connections (mail, push, etc.), so include standard CAs in that file too.

If the SSO is down, everybody who is logged in stays logged in.

## Email

Admin, Server, "Email". Any mail server works, such as your provider's. Raff then sends invitations and unread activity emails (users choose which in Settings). Without a mail server, share invitation links yourself.

The same as environment variables:

```sh
RAFF__MAIL__HOST=smtp.example.com
RAFF__MAIL__FROM=raff@example.com
RAFF__MAIL__USER=raff@example.com
RAFF__MAIL__PASSWORD=...
RAFF__MAIL__SECURITY=tls      # or starttls, or none for one on the same computer
RAFF__MAIL__PORT=465          # only if it is an unusual one
```

## The only admin cannot log in any more

```sh
docker compose exec raff raff link you@example.com
```

The link also works with "SSO only". And if the SSO itself is gone for good, `RAFF__SSO__ONLY=false` lets passwords in again.
