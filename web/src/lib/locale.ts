const language = document.documentElement.lang; // see first.js

/** For dates and numbers. English is not the same everywhere: "7:02 PM" here, "19:02" there. */
export const locale = navigator.languages.find((one) => one.split("-")[0] === language) ?? language;
