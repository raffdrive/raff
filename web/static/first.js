// Runs before anything is drawn, so already the first moment has the chosen colours and side bar.
try {
  Object.assign(document.documentElement.dataset, JSON.parse(localStorage.choices));
  for (const one of document.querySelectorAll("meta[name=theme-color]"))
    one.content = localStorage.bar || one.content;
} catch {
  // Nothing chosen on this device yet.
}
// The language too, and its words. The server needs to know it as well, for errors.
{
  const page = document.documentElement;
  const wanted = [page.dataset.language, ...navigator.languages].map((one) => one?.split("-")[0]);
  page.lang = wanted.find((one) => one && page.dataset.languages.split(" ").includes(one)) ?? "en";
  if (["ar", "fa", "he", "ur"].includes(page.lang)) page.dir = "rtl";
  document.cookie = `language=${page.lang}; path=/; max-age=31536000; samesite=lax`;
  const link = document.createElement("link");
  // With the version, so the browser keeps them until there is a new one. As in texts.ts.
  const href = `/words/${page.lang}.js?v=${page.dataset.version}`;
  document.head.append(Object.assign(link, { rel: "modulepreload", href }));
}
// A part of the app itself can get lost, for example when a phone changes its network. Nobody has
// done anything here yet, so it simply starts again.
addEventListener("unhandledrejection", ({ reason }) => {
  const starts = () => reason instanceof TypeError && document.getElementById("frame");
  if (starts()) setTimeout(() => starts() && location.reload(), 2000);
});
// The letters too, so the first words do not change their look a moment later.
void document.fonts.load('1em "Readex Pro Variable"');
// And what will be on the screen, while the app itself is still on its way. The address has to be
// exactly the one that the app asks for, see folder.ts.
try {
  const [, folder = location.pathname === "/" && localStorage.home] =
    /^\/folder\/([\w-]+)$/.exec(location.pathname) ?? [];
  const ahead = [folder && `/api/folders/${folder}?most=200`, folder && "/api/drives"];
  if (location.pathname === "/") ahead.push(folder && "/api/recent");
  for (const href of ahead.filter(Boolean)) {
    const link = document.createElement("link");
    document.head.append(
      Object.assign(link, { rel: "preload", as: "fetch", crossOrigin: "anonymous", href }),
    );
  }
} catch {
  // This browser keeps nothing. Then it comes a moment later.
}
