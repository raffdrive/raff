/** Where somebody is in a PDF or in code. Every file begins with a new one. */
export class Reading {
  /** Its first page can be seen, or it asks for its password. Until then, something stands for it. */
  isReady = $state(false);
  isSearching = $state(false);
  page = $state.raw<{ number: number; count: number }>();
}
