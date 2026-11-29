# 0065. Forms, the AI window and the script library

Status: accepted (0.7.3)

## Context

Questions that need several answers were chains of one-line questions or
words typed in one field (`re:`, `has:`, `| width=3`). The AI was a separate
command for each use. Scripts had no home, and every script began with
`await pnxr.…`.

## Decisions

- One form dialog (`FormDialog`) for the terminal and the window: text,
  toggle, choice and button fields, errors under the field, a live preview.
  Search, select by mask and multi-rename use it. Old typed words keep working.
- Ctrl+A asks the AI in every form or list. The AI has one small window of its
  own (Generate, or Refine/Redo when there is content); it fills the form it
  came from. Toggles need no key.
- Scripts and plugins have windows under Settings. A deleted script is moved,
  not removed. Titles live in header comments of the file, so a rename never
  loses keys (the id is the file name).
- The script library is synchronous and global. Its operations run on their own
  runtime and block the script thread; `pnxr.*` stays for existing plugins. The
  runtime (`library.js`), the types (`library.d.ts`) and the AI prompt come from
  the same files, and a test checks that every declared function exists.
- Not done in 0.7.3: library functions that ask the user (`ask`, `confirm`,
  `choose`, `notify`), `clipboard`, `settings`, `job`, `archive`, and editor
  completion inside the Scripts window.
