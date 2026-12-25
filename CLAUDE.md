# Rules for whoever writes code here

A person reads every line. Write less, and make it easy to read.

- One change does one thing, about 400 lines or less. Tests come first.
- Run `./check` before you say it is done.
- Before a phase is reviewed, run `./check speed` alone. Its numbers belong to the review.
- After changing a query or an address of the API, run `./check update`.
- The version before must still work with your tables: add, never remove or rename.
- Very good library, or our own? The library, unless ours is about twice as good. Add the line to `LIBRARIES.md`.
- Comments say why, in plain words. No comment repeats the code.
- This project becomes public. No names, addresses or files of real people or servers, also not in commit messages.

| Folder | What is in it | Never |
| --- | --- | --- |
| `server/api` | Web addresses, the `raff` program | SQL, looking inside a file |
| `server/core` | The rules of Raff | SQL, web addresses |
| `server/db` | All SQL, one file per area | |
| `server/helper` | Background jobs, reading files | |
| `web` | The website, see `DESIGN.md` | Other colours or fonts than in `DESIGN.md` |
| `tests` | Tests of the whole thing | |
