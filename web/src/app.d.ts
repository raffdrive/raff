declare namespace App {
  interface PageState {
    /** The file was opened from the list below it, so "back" goes there. */
    isOnTop?: boolean;
    /** The only file of a public link is open. */
    isOpen?: boolean;
  }
}
