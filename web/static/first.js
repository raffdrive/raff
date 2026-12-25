// Runs before anything is drawn, so already the first moment has the chosen colours and side bar.
try {
  Object.assign(document.documentElement.dataset, JSON.parse(localStorage.choices));
} catch {
  // Nothing chosen on this device yet.
}
// The letters too, so the first words do not change their look a moment later.
void document.fonts.load('1em "Readex Pro Variable"');
