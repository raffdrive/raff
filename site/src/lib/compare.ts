import results from "../../../compare/results.json";
import { doc, GITHUB } from "@/lib/links";

export type Name = keyof typeof results.servers;
type Measure = Exclude<keyof (typeof results.servers)[Name], "image" | "rounds">;

export const names: Record<Name, string> = { raff: "Raff", nextcloud: "Nextcloud", opencloud: "OpenCloud", seafile: "Seafile" };
export const all = Object.keys(names) as Name[];
export const { day, computer } = results;
export const version = (name: Name) => results.servers[name].image.split(":")[1]?.replace(/-.*/, "") ?? "";

/** One number of every server, the best one first, and how long its bar is compared to the longest. */
export function measured(what: Measure) {
  const each = all.map((name) => ({ name, value: results.servers[name][what] })).sort((a, b) => a.value - b.value);
  const longest = Math.max(...each.map((one) => one.value));
  return each.map((one) => ({ ...one, width: Math.max((one.value / longest) * 100, 0.7) }));
}

/** yes: it comes with it. more: it needs another program, or money. no: it is not there. */
export interface Cell {
  is: "yes" | "more" | "no";
  text: string;
  /** Where that is written. */
  from?: string | undefined;
}
const yes = (text = "Yes", from?: string): Cell => ({ is: "yes", text, from });
const more = (text: string, from?: string): Cell => ({ is: "more", text, from });
const no = (text = "No", from?: string): Cell => ({ is: "no", text, from });

const nextcloud = "https://docs.nextcloud.com/server/latest/admin_manual";
const opencloud = "https://docs.opencloud.eu/docs/dev/server/services";
const opencloudCompose = "https://github.com/opencloud-eu/opencloud-compose";
const seafile = "https://manual.seafile.com/14.0";
const seafileFeatures = "https://www.seafile.com/en/features/";

export const features: { title: string; rows: { what: string; cells: Record<Name, Cell> }[] }[] = [
  {
    title: "Finding things",
    rows: [
      {
        what: "Words inside files",
        cells: {
          raff: yes("Built in"),
          nextcloud: more("With three more apps", "https://github.com/nextcloud/fulltextsearch/wiki"),
          opencloud: more("With Apache Tika", `${opencloud}/search/information`),
          seafile: more("In the paid edition, free for 3 people", seafileFeatures),
        },
      },
      {
        what: "Words in scans and photos",
        cells: {
          raff: yes("Built in, an admin switches it on"),
          nextcloud: more("One more app, made for version 32 at most", "https://apps.nextcloud.com/apps/files_fulltextsearch_tesseract"),
          opencloud: more("With the full version of Tika", opencloudCompose),
          seafile: more("With Seafile AI", seafileFeatures),
        },
      },
      {
        what: "Search by meaning: “baking” finds the bread recipe",
        cells: {
          raff: yes("Built in, needs about 100 MB of memory", doc("settings.md")),
          nextcloud: more("With Context Chat, which asks for 8 GB of memory and a GPU, or for 12 GB", `${nextcloud}/ai/app_context_chat.html`),
          opencloud: no("Not in its documentation"),
          seafile: more("In the paid edition, free for 3 people", seafileFeatures),
        },
      },
    ],
  },
  {
    title: "Every day",
    rows: [
      {
        what: "Older versions, and a bin",
        cells: { raff: yes(), nextcloud: yes(), opencloud: yes(), seafile: yes() },
      },
      {
        what: "Links with a password and an expiry date",
        cells: { raff: yes(), nextcloud: yes(), opencloud: yes(), seafile: yes() },
      },
      {
        what: "Photos upload from the phone by themselves",
        cells: {
          raff: yes("Yes, also while the app is closed"),
          nextcloud: yes(),
          opencloud: yes(
            "Yes. On an iPhone only while the app is open",
            "https://docs.opencloud.eu/docs/user/ios-app/general/settings/auto-upload-photos-and-videos",
          ),
          seafile: yes("Yes", seafileFeatures),
        },
      },
      {
        what: "A network drive (WebDAV)",
        cells: { raff: yes(), nextcloud: yes(), opencloud: yes(), seafile: yes("Yes, once switched on", `${seafile}/extension/webdav/`) },
      },
      {
        what: "A program that keeps a folder on your computer the same",
        cells: { raff: no("No, only the network drive"), nextcloud: yes(), opencloud: yes(), seafile: yes() },
      },
    ],
  },
  {
    title: "Working together",
    rows: [
      {
        what: "Edit Office files together in the browser",
        cells: {
          raff: no("Not yet, it is planned"),
          nextcloud: more("With Nextcloud Office", "https://nextcloud.com/office/"),
          opencloud: more("With Collabora or OnlyOffice", `${opencloud}/collaboration/information`),
          seafile: more("With Collabora or OnlyOffice", `${seafile}/extension/only_office/`),
        },
      },
      {
        what: "Calendar and contacts",
        cells: {
          raff: no("No, and not planned"),
          nextcloud: yes("Yes", "https://nextcloud.com/groupware/"),
          opencloud: more("With Radicale", opencloudCompose),
          seafile: no(),
        },
      },
      {
        what: "Chat and video calls",
        cells: { raff: no("No, and not planned"), nextcloud: yes("Yes", "https://nextcloud.com/talk/"), opencloud: no(), seafile: no() },
      },
    ],
  },
  {
    title: "Safety",
    rows: [
      {
        what: "Virus scanner",
        cells: {
          raff: more("With ClamAV, which needs 2 to 4 GB of memory", doc("settings.md#virus-scanner")),
          nextcloud: more("With an app and ClamAV", `${nextcloud}/configuration_server/antivirus_configuration.html`),
          opencloud: more("With ClamAV, and up to 7 GB of memory more for a file of 844 MB", `${opencloud}/antivirus/information`),
          seafile: more("In the paid edition, free for 3 people", `${seafile}/extension/virus_scan/`),
        },
      },
      {
        what: "Encrypted so that even the server cannot read it",
        cells: {
          raff: no(),
          nextcloud: yes("Yes, for folders you choose", "https://nextcloud.com/encryption/"),
          opencloud: yes("Yes, in vaults", "https://opencloud.eu/en/news/guest-accounts-and-end-end-encryption-openclouds-new-features"),
          seafile: yes("Yes, for libraries you choose", `${seafile}/administration/security_features/`),
        },
      },
      {
        what: "Log in with the SSO of your company",
        cells: {
          raff: yes(),
          nextcloud: more("With an app", "https://github.com/nextcloud/user_oidc"),
          opencloud: yes(),
          seafile: yes("Yes", `${seafile}/config/oauth/`),
        },
      },
    ],
  },
  {
    title: "About it",
    rows: [
      {
        what: "Containers in our test",
        cells: { raff: yes("2"), nextcloud: yes("4"), opencloud: yes("1"), seafile: yes("3") },
      },
      {
        what: "Around since",
        cells: { raff: yes("2026, this is version 0.1"), nextcloud: yes("2016"), opencloud: yes("2025, out of ownCloud"), seafile: yes("2012") },
      },
      {
        what: "Licence",
        cells: {
          raff: yes("AGPL-3.0", `${GITHUB}/blob/main/LICENSE`),
          nextcloud: yes("AGPL-3.0"),
          opencloud: yes("Apache-2.0"),
          seafile: yes("AGPL-3.0, and a paid edition"),
        },
      },
    ],
  },
];
