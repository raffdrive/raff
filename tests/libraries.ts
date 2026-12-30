// Two checks that no ready-made tool does for us:
// 1. every library we ask for has a line in LIBRARIES.md, and every line is still used
// 2. every package of the web, the relay and the site has a licence we may use (server/deny.toml does this for Rust)
import { $, Glob } from "bun";

const licences = `0BSD, Apache-2.0, Apache-2.0 WITH LLVM-exception, BlueOak-1.0.0, BSD-2-Clause, BSD-3-Clause,
  ISC, MIT, MPL-2.0, OFL-1.1, PSF-2.0, Python-2.0`.split(/,\s+/);
/** Only helps while building, and nothing of it is in what we give to others. Sharp is a tool of wrangler for pictures. */
const onlyForBuilding = /^(@img\/sharp-libvips-.*|@speed-highlight\/core|mdn-data)$/;
/** They say it only in a text file, which somebody has read. */
const readByHand: Record<string, string> = { "combine-errors": "MIT", "svelte-toolbelt": "MIT" };
const root = `${import.meta.dir}/..`;
const problems: string[] = [];

const android = Bun.TOML.parse(await Bun.file(`${root}/android/gradle/libs.versions.toml`).text()) as {
  libraries: Record<string, { module: string }>;
  plugins: Record<string, { id: string }>;
};
type Crate = { dependencies: { name: string; path?: string }[] };
const server: { packages: Crate[] } =
  await $`cargo metadata --no-deps --format-version 1 --manifest-path ${root}/server/Cargo.toml`.json();
const scripts = await Promise.all(["web", "relay", "site"].map((part) => Bun.file(`${root}/${part}/package.json`).json()));
const iphone = Bun.YAML.parse(await Bun.file(`${root}/ios/project.yml`).text()) as { packages: Record<string, object> };
const gems = await Bun.file(`${root}/stores/Gemfile`).text();
const used = new Set([
  ...server.packages.flatMap((p) => p.dependencies.filter((d) => !d.path).map((d) => d.name)),
  ...Object.values(android.libraries).map(({ module }) => module),
  ...Object.values(android.plugins).map(({ id }) => id),
  ...scripts.flatMap((it) => Object.keys({ ...it.dependencies, ...it.devDependencies })),
  ...Object.keys(iphone.packages),
  ...[...gems.matchAll(/^gem "([^"]+)"/gm)].map((m) => m[1]!),
]);
const list = await Bun.file(`${root}/LIBRARIES.md`).text();
const listed = new Set([...list.matchAll(/^\| `([^`]+)`/gm)].map((m) => m[1]!));

for (const name of used.difference(listed)) problems.push(`${name}: not in LIBRARIES.md`);
for (const name of listed.difference(used)) problems.push(`${name}: in LIBRARIES.md, but not used`);

for (const file of new Glob("{web,relay,site}/node_modules/**/package.json").scanSync({ cwd: root, dot: true })) {
  // Only the package's own file, not examples and parts inside it.
  if (!/(^|node_modules\/)(@[^/]+\/)?[^/]+\/package\.json$/.test(file)) continue;
  const about = await Bun.file(`${root}/${file}`).json();
  const { name, version } = about;
  const license: string | undefined = about.license ?? readByHand[name];
  // With "MIT OR CC0-1.0" we may choose.
  const choices: string[] = license?.replace(/^\((.*)\)$/, "$1").split(" OR ") ?? [];
  if (version && !onlyForBuilding.test(name) && !choices.some((choice) => licences.includes(choice))) problems.push(`${name}: licence ${JSON.stringify(license)}`);
}

for (const problem of problems) console.error(`error: ${problem}`);
process.exit(problems.length ? 1 : 0);
