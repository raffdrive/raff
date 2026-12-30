# The relay for iPhones

Apple only takes messages from whoever makes an app, signed with a key that nobody else may have. So a Raff cannot send them to an iPhone itself. It gives them to this small program, which signs them and hands them over. It runs at Cloudflare, and everything about it is in this folder.

Phones with Android need none of this. Their messages go straight from your Raff to the push service of the phone.

## What it can see

Your Raff locks every message before it leaves, and only the iPhone has the key ([RFC 8291](https://www.rfc-editor.org/rfc/rfc8291), the same as for browsers).

|                                                  | Relay | Apple |
| ------------------------------------------------ | ----- | ----- |
| Names, files, what happened                      | no    | no    |
| That a message came, and when                    | yes   | yes   |
| For which iPhone, as a number that Apple made up | yes   | yes   |
| From which IP address your Raff sends            | yes   | no    |

All messages have the same length, or twice that if there is a very long name in it.

It writes nothing down but errors of Apple, without the iPhone. It keeps only a random word for each ticket that was withdrawn, for a year at most. You cannot check from outside what runs there, and need not: the lock holds even if it runs something else. The worst it could do is lose messages, or show one that only says that there is something new.

Whoever does not want it leaves the switch in the app off. Then nothing goes there.

## Who may send

Only the Raff that the iPhone chose. Otherwise everybody who once learned the number of an iPhone could make messages appear on it.

1. The iPhone asks for a ticket: here is my number, the public key of my Raff, and a random word.
2. The ticket comes back through Apple, without anything to see. Whoever asks for the iPhone of somebody else never gets it.
3. The iPhone gives the ticket to its Raff, as the address for messages. The Raff never learns the number.
4. The Raff signs each message, as for every browser ([RFC 8292](https://www.rfc-editor.org/rfc/rfc8292)). The relay opens the ticket, and compares the key.

| Somebody has                | What they get                |
| --------------------------- | ---------------------------- |
| The number of an iPhone     | 404                          |
| A ticket                    | 401, or 403 with another key |
| A ticket that was withdrawn | 410                          |
| A ticket that is a year old | 404                          |

The ticket is locked with `TICKET_KEY`, so there is no list of iPhones. When somebody opens the app, it asks for a new one if the old one is more than 30 days old, or if its Raff does not have it any more. It withdraws tickets that it does not need: when somebody logs out, moves the switch or gets a new one. Without a network it does that the next time it is open.

What is left: whoever knows the number of an iPhone can still ask for tickets for it. The iPhone shows nothing and throws them away, but Apple may slow down such silent messages if there are many. Then it can take longer to switch messages on. The relay takes about 5 a minute from one sender for one iPhone.

## The code

| File               | What it does                        |
| ------------------ | ----------------------------------- |
| `src/index.ts`     | What can be asked, and every answer |
| `src/ticket.ts`    | Makes, opens and withdraws tickets  |
| `src/signature.ts` | Checks who sends                    |
| `src/apple.ts`     | Talks to Apple                      |

## Run your own

You only need that if you also build the app yourself, with your own account at Apple: your key only works for your app.

```sh
bun install && bun run types               # what the Worker may use, as types. Made from wrangler.jsonc
bun run test                               # in the same runtime as at Cloudflare
# first change the address in wrangler.jsonc, and APP
bunx wrangler secret put APPLE_KEY         # what is in the .p8 file
bunx wrangler secret put APPLE_KEY_ID
bunx wrangler secret put APPLE_TEAM
openssl rand -base64 32 | bunx wrangler secret put TICKET_KEY
bunx wrangler deploy
```

Then write its address into `ios/project.xcconfig`, as `RAFF_RELAY`.
