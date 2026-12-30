# Log in, SSO and email

People log in with a password, a passkey, an authenticator app, or the SSO of your home or company. An admin invites them: Admin, People.

## Log in with your SSO

Admin, Server, "Add an SSO". It shows the address that your SSO wants to know (redirect URL). Then Raff needs three things: the address of the SSO, a client ID and a client secret.

| SSO | Its address |
| --- | --- |
| Kanidm | `https://idm.example.com/oauth2/openid/raff` |
| Keycloak | `https://sso.example.com/realms/NAME` |
| Authentik | `https://sso.example.com/application/o/raff/` |
| Google | `https://accounts.google.com` |
| Another one | whatever it calls issuer. It has to speak OpenID Connect |

**SSO only.** Most homes want one way to log in. Admin, Server, "SSO only" switches off passwords, authenticator apps and passkeys for everybody. Whoever has not connected the SSO yet needs a new link from an admin.

**In a file instead.** All of this also works as environment variables, for example in `.env`. A new Raff then needs no password at all, not even for the setup:

```sh
RAFF__SSO__ADDRESS=https://idm.example.com/oauth2/openid/raff
RAFF__SSO__CLIENT_ID=raff
RAFF__SSO__CLIENT_SECRET=...
RAFF__SSO__NAME=Kanidm        # what the button says
RAFF__SSO__NEW_PEOPLE=true    # everybody there gets an account, without an invitation
RAFF__SSO__ONLY=true          # no passwords, authenticator apps or passkeys
```

The SSO wants to know a redirect URL: the address of your Raff with `/api/sso/callback` at the end. What is set here is shown in the browser, but can only be changed here. If you take a line away, the last value stays, and an admin can change it in the browser again.

Does your SSO have a certificate from your own authority? Add its file to the `volumes` of `raff` in `compose.yaml`, such as `./ca.pem:/ca.pem:ro`, and put `SSL_CERT_FILE=/ca.pem` into `.env`. It replaces the usual list for everything that Raff connects to, such as mail servers and push services, so the file needs the usual certificates too.

If the SSO is down, everybody who is logged in stays logged in.

## Email

Admin, Server, "Email". Any mail server works, such as the one of your provider. Then Raff sends invitations, and tells people about what they have not seen yet. Everybody chooses in Settings what they want to hear about. Without a mail server you pass invitations on yourself.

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
