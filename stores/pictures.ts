// Makes the pictures for the stores: a screen of the app, in a phone, below a few words.
//   bun stores/pictures.ts            all of them, into stores/pictures/<device>
// The screens are in stores/pictures/raw/<device>. All names, files and photos in them are made up or free (CC0).
import { existsSync, mkdirSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import type { Page } from "playwright";
import { load, text } from "./texts.ts";

const { chromium }: typeof import("playwright") = createRequire(`${import.meta.dir}/../web/package.json`)("playwright");

const here = `${import.meta.dir}/pictures`;
const texts = load("en");
const caption = (name: string) => text(texts, `pictures.${name}`);

/** What the stores ask for: https://developer.apple.com/help/app-store-connect/reference/screenshot-specifications */
const devices = [
  { device: "android", width: 1080, height: 1920 },
  { device: "iphone", width: 1320, height: 2868 },
  { device: "ipad", width: 2064, height: 2752 },
];

const data = (path: string, type: string) => `data:${type};base64,${readFileSync(path).toString("base64")}`;
const font = data(
  `${import.meta.dir}/../web/node_modules/@fontsource-variable/readex-pro/files/readex-pro-latin-wght-normal.woff2`,
  "font/woff2",
);
const icon = data(`${import.meta.dir}/../web/static/icon.svg`, "image/svg+xml");

/** The shapes of the small tiles that stand for a kind of file in the app, here as large as the picture. */
const tiles = {
  star: '<path d="M7 7h34v34H7z"/><path d="M24 0 48 24 24 48 0 24z"/>',
  flower: '<circle cx="24" cy="12" r="12"/><circle cx="24" cy="36" r="12"/><circle cx="12" cy="24" r="12"/><circle cx="36" cy="24" r="12"/>',
  diamond: '<path fill-rule="evenodd" d="M24 0 48 24 24 48 0 24zm0 14L14 24l10 10 10-10z"/>',
  compass: '<path d="M24 0c3 15 9 21 24 24-15 3-21 9-24 24-3-15-9-21-24-24 15-3 21-9 24-24z"/>',
};

type Picture = {
  name: string;
  /** One phone, or two: the second lies behind the first. */
  screens: [front: string, behind?: string];
  ground: string;
  ink?: string;
  tile: keyof typeof tiles;
};
const pictures: Picture[] = [
  { name: "files", screens: ["files"], ground: "#1c3f94", tile: "star" },
  { name: "search", screens: ["search"], ground: "#f0b429", ink: "#221802", tile: "compass" },
  { name: "photos", screens: ["photos", "upload"], ground: "#0f7478", tile: "flower" },
  { name: "share", screens: ["share"], ground: "#b3412a", tile: "diamond" },
  { name: "open", screens: ["photo", "pdf"], ground: "#e0e8fa", ink: "#17357e", tile: "compass" },
  { name: "dark", screens: ["files", "files-dark"], ground: "#e0e8fa", ink: "#17357e", tile: "star" },
];

const shell = (style: string, body: string) => `<!doctype html><meta charset="utf-8"><style>
  @font-face { font-family: Readex; src: url(${font}); font-weight: 160 700 }
  * { box-sizing: border-box; margin: 0 }
  body { width: 100vw; height: 100vh; overflow: hidden; position: relative; font-family: Readex; container-type: size }
  .tile { position: absolute; opacity: 0.1; fill: currentColor }
  h1 { font-weight: 600; letter-spacing: -0.022em; line-height: 1.14; text-wrap: balance }
  /* The phone is wider than its screen by the same on every side. */
  .phone { position: absolute; background: #0a0d14; box-shadow: 0 2cqw 7cqw #0a0d1455 }
  .phone img { display: block; width: 100%; height: 100% }
  ${style}
</style>${body}`;

const screenOf = (device: string, name: string) => data(`${here}/raw/${device}/${name}.webp`, "image/webp");

function html({ name, screens, ground, ink = "#fff", tile }: Picture, device: string) {
  const isPad = device === "ipad";
  const [front, behind] = screens;
  const phone = (screen: string, wide: number, left: number, top: number) => `
    <div class="phone" style="width: ${wide}cqw; left: ${left}cqw; top: ${top}cqh"><img src="${screenOf(device, screen)}"></div>`;
  const words = `<h1>${caption(name)}</h1>`;
  const art = `<svg class="tile" viewBox="0 0 48 48" style="width: 118cqw; left: -9cqw; top: 30cqh">${tiles[tile]}</svg>`;
  const style = `
    body { background: ${ground}; color: ${ink} }
    h1 { position: absolute; inset: ${isPad ? 6.5 : 6}cqh 9cqw auto; font-size: ${isPad ? 6.4 : 9.2}cqw; text-align: center }
    .phone { padding: 1.5cqw; border-radius: ${isPad ? 3.4 : 5.8}cqw }
    .phone img { border-radius: ${isPad ? 2 : 4.3}cqw }`;
  const top = device === "android" ? 23.5 : 21;
  const wide = isPad ? 76 : 75;
  const middle = (100 - wide) / 2;
  if (!behind) return shell(style, art + words + phone(front, wide, middle, top));
  if (name === "dark") {
    // The same screen twice, and one half is dark. The wall behind it too.
    const night = "polygon(0 78cqh, 100cqw 10cqh, 100cqw 100cqh, 0 100cqh)";
    return shell(
      `${style} .night { position: absolute; inset: 0; clip-path: ${night}; background: #10141f; color: #fff }`,
      art + words + phone(front, wide, middle, top) +
        `<div class="night">${art}${phone(behind, wide, middle, top)}</div>`,
    );
  }
  const each = 54;
  return shell(style, art + words + phone(behind, each, 4, top) + phone(front, each, 96 - each, top + 16));
}

/** The wide picture at the top of the page in Google Play, which may cut off some of each side. */
const feature = () =>
  shell(
    `body { background: #1c3f94; color: #fff }
     .name { position: absolute; left: 11cqw; top: 25cqh; display: flex; align-items: center; gap: 1.2cqw; font: 600 2.9cqw Readex }
     .name img { width: 5.6cqw }
     h1 { position: absolute; left: 11cqw; top: 42cqh; width: 42cqw; font-size: 5cqw }
     .phone { width: 31cqw; padding: 0.7cqw; border-radius: 2.6cqw }
     .phone img { border-radius: 1.9cqw }`,
    `<svg class="tile" viewBox="0 0 48 48" style="width: 47cqw; left: 51cqw; top: 2cqh">${tiles.star}</svg>
     <div class="name"><img src="${icon}">Raff Drive</div><h1>${caption("files")}</h1>
     <div class="phone" style="right: 9cqw; top: 14cqh"><img src="${screenOf("android", "files")}"></div>`,
  );

async function shoot(page: Page, path: string, size: { width: number; height: number }, content: string) {
  await page.setViewportSize(size);
  await page.setContent(content);
  await page.evaluate(() => document.fonts.ready);
  mkdirSync(path.replace(/\/[^/]*$/, ""), { recursive: true });
  await page.screenshot(path.endsWith(".png") ? { path } : { path, type: "jpeg", quality: 92 });
  console.log(path.slice(here.length + 1));
}

const browser = await chromium.launch();
const page = await browser.newPage();
for (const { device, ...size } of devices) {
  for (const [at, picture] of pictures.entries()) {
    const [front, behind] = picture.screens.filter((it) => it && existsSync(`${here}/raw/${device}/${it}.webp`));
    // Not every device has a second screen. Without the first one, nobody had the device at hand yet.
    if (front !== picture.screens[0] || (picture.name === "dark" && !behind)) continue;
    await shoot(page, `${here}/${device}/${at + 1}-${picture.name}.jpg`, size, html({ ...picture, screens: [front, behind] }, device));
  }
}
await shoot(page, `${here}/play/feature.jpg`, { width: 1024, height: 500 }, feature());
await shoot(page, `${here}/play/icon.png`, { width: 512, height: 512 }, shell("body { background: #1c3f94 } img { position: absolute; inset: 0; width: 100% }", `<img src="${icon}">`));
await browser.close();
