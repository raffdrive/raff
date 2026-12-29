import { connect, createServer, type AddressInfo, type Socket } from "node:net";

/** A slow network between the browser and Raff. It can break in the middle, and come back. */
export async function slowNetwork(bytesPerSecond: number) {
  const { hostname, port } = new URL(process.env.RAFF_URL ?? "http://localhost:8480");
  const open = new Set<Socket>();
  let isBroken = false;
  let isStuck = false;
  const network = createServer((browser) => {
    if (isBroken) return browser.destroy();
    const raff = connect(Number(port), hostname);
    for (const [one, other] of [
      [browser, raff],
      [raff, browser],
    ] as const) {
      open.add(one);
      one.on("error", () => {});
      one.on("close", () => {
        open.delete(one);
        other.destroy();
      });
    }
    raff.pipe(browser);
    let sent = 0;
    browser.on("data", (bytes) => {
      raff.write(bytes);
      browser.pause();
      sent += bytes.length;
      if (isStuck && sent > 100_000) return void (isStuck = false);
      setTimeout(() => browser.resume(), (bytes.length / bytesPerSecond) * 1000);
    });
  });
  await new Promise<void>((ready) => network.listen(0, "127.0.0.1", ready));
  return {
    url: `http://localhost:${(network.address() as AddressInfo).port}/`,
    breaks() {
      isBroken = true;
      for (const socket of open) socket.destroy();
    },
    /** Nothing moves any more in the next connection that sends a lot, and nobody says so. */
    getsStuck: () => (isStuck = true),
    comesBack: () => (isBroken = false),
    becomes: (speed: number) => (bytesPerSecond = speed),
    [Symbol.dispose]() {
      this.breaks();
      network.close();
    },
  };
}
