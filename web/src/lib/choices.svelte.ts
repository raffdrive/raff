// What a person chose on this device. It stays on the device and is never sent.
const start = { sideBar: "slim" as "slim" | "wide", colours: "auto" as "auto" | "light" | "dark" };

function load(): typeof start {
  try {
    return { ...start, ...JSON.parse(localStorage.getItem("choices") ?? "{}") };
  } catch {
    return { ...start };
  }
}

export const choices = $state(load());

/** Call once, in the outermost layout. */
export function keepChoices() {
  $effect.pre(() => {
    document.documentElement.dataset.colours = choices.colours;
    localStorage.setItem("choices", JSON.stringify(choices));
  });
}
