# The relay for iPhones

Apple only takes messages from whoever makes an app, signed with a key that nobody else may have. So a Raff cannot send them to an iPhone itself. It gives them to this small program, which signs them and hands them over. It runs at Cloudflare, and `worker.ts` is all of it.

Phones with Android need none of this. Their messages go straight from your Raff to the push service of the phone.

## What it can see

Your Raff locks every message before it leaves, and only the iPhone has the key ([RFC 8291](https://www.rfc-editor.org/rfc/rfc8291), the same as for browsers).

|                                                  | Relay | Apple |
| ------------------------------------------------ | ----- | ----- |
| Names, files, what happened                      | no    | no    |
| That a message came, when, how long it is        | yes   | yes   |
| For which iPhone, as a number that Apple made up | yes   | yes   |
| The address of your Raff                         | yes   | no    |

It keeps nothing and writes nothing down but errors of Apple, without the iPhone. You cannot check from outside what runs there, and need not: the lock holds even if it runs something else. The worst it could do is lose messages, or show one that only says that there is something new.

Whoever does not want it leaves the switch in the app off. Then nothing goes there.

## Run your own

You only need that if you also build the app yourself, with your own account at Apple: your key only works for your app.

```sh
bun test
bunx wrangler deploy                       # first change the address in wrangler.jsonc, and APP
bunx wrangler secret put APPLE_KEY         # what is in the .p8 file
bunx wrangler secret put APPLE_KEY_ID
bunx wrangler secret put APPLE_TEAM
```

Then write its address into `ios/project.xcconfig`, as `RAFF_RELAY`.
