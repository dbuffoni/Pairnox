// The script library: global functions a script uses without importing
// anything. They are synchronous: write a script from top to bottom, with no
// `await`. (`pnxr.*`, in the file above, is the older asynchronous API; plugins
// and scripts written for it keep working.)
//
// A script may only touch the locations it is allowed to (the permissions of
// the plugin, or `pnxr run --allow-read/--allow-write`); a refusal throws.

/** A file or a folder. */
declare class Item {
  /** The location, usable everywhere. */
  readonly path: string;
  /** The last part of the path. */
  readonly name: string;
  /** The folder it is in. */
  readonly dir: string;
  exists(): boolean;
  /** Size in bytes (0 for a folder). */
  readonly size: number;
  /** When it was changed, or null when it is not known. */
  readonly modified: Date | null;
  isDir(): boolean;
}

/** What `File.image()` says about a picture. */
interface ImageInfo {
  /** A perceptual hash: 16 hexadecimal digits; resized or saved-again copies differ in a few bits. */
  hash: string;
  width: number;
  height: number;
  /** Size of the file in bytes. */
  bytes: number;
}

/** What `copyTo` does when the name is already there. */
type ConflictPolicy =
  | "fail"
  | "overwrite"
  | "overwrite-if-newer"
  | "overwrite-if-different-size"
  | "skip"
  | "keep-both";

declare class File extends Item {
  /** The name without its extension. */
  readonly stem: string;
  /** The extension without the dot ("" when there is none). */
  readonly ext: string;
  /** The whole file as UTF-8 text. */
  text(): string;
  /** The lines of the file. */
  lines(): string[];
  /** The file read as JSON. */
  json(): any;
  /** Replaces the file with `content`; returns the file. */
  write(content: string): File;
  /** Replaces the file with `value` as JSON; returns the file. */
  writeJson(value: unknown): File;
  /** Adds `content` at the end; returns the file. */
  append(content: string): File;
  /** Copies into the folder `destination`; returns the copy. */
  copyTo(destination: string | Dir, options?: { conflict?: ConflictPolicy }): File;
  /** Moves into the folder `destination` (in the same place); returns it there. */
  moveTo(destination: string | Dir): File;
  /** Gives it another name in the same folder; returns it. */
  renameTo(name: string): File;
  /** Deletes the file. */
  remove(): void;
  /** The picture's hash and size, or null when it is not a picture. */
  image(): ImageInfo | null;
}

declare class Dir extends Item {
  /** What is inside: folders first, then by name. */
  list(): (File | Dir)[];
  /** The files inside. */
  files(): File[];
  /** The folders inside. */
  dirs(): Dir[];
  /** Everything inside and below. */
  all(): (File | Dir)[];
  /** A file of this folder (it need not exist yet). */
  file(name: string): File;
  /** A folder of this folder (it need not exist yet). */
  dir(name: string): Dir;
  /** Creates the folder if it is not there; returns it. */
  make(): Dir;
  /** Copies into the folder `destination`; returns the copy. */
  copyTo(destination: string | Dir, options?: { conflict?: ConflictPolicy }): Dir;
  /** Deletes the folder and everything in it. */
  remove(): void;
}

/** The file at a location. */
declare function file(location: string): File;
/** The folder at a location. */
declare function dir(location: string): Dir;
/** The folder of the active panel (the current folder when run from the command line). */
declare const panel: Dir;
/** The folder of the other panel, or null. */
declare const other: Dir | null;
/** The selected files and folders (or the one under the cursor). */
declare const selection: readonly (File | Dir)[];
/** A picture's hash and size, or null. */
declare function image(location: string): ImageInfo | null;

/** What a program started with `run` did. */
interface RunResult {
  /** Exit code (-1 when it was ended by a signal). */
  code: number;
  stdout: string;
  stderr: string;
}
/** Starts a program the permissions name and waits for it; no shell is used. */
declare function run(program: string, args?: string[], options?: { cwd?: string }): RunResult;

/** Names of the parts of a path. */
declare const path: {
  join(...parts: string[]): string;
  basename(path: string): string;
  dirname(path: string): string;
  /** The extension without the dot. */
  ext(path: string): string;
  /** The name without its extension. */
  stem(path: string): string;
};

/** Prints a line. */
declare function log(...values: unknown[]): void;
/** Prints a line that says something is not as expected. */
declare function warn(...values: unknown[]): void;
/** Says how far a long job is (`done` of `total`). */
declare function progress(done: number, total: number, label?: string): void;

/** The current date and time. */
declare function now(): Date;
/** Today as "YYYY-MM-DD". */
declare function today(): string;
/** A date as text; YYYY, MM, DD, HH, mm and ss stand for its parts. */
declare function format(date: Date | number | string, pattern?: string): string;

/** Lower case words joined by dashes: "My File (1)" gives "my-file-1". */
declare function slug(text: string): string;
/** A number as text with leading zeros: pad(7, 3) gives "007". */
declare function pad(value: number | string, width?: number): string;
/** A sorted copy; `key` is a property name or a function. */
declare function sortBy<T>(items: readonly T[], key: keyof T | ((item: T) => unknown), descending?: boolean): T[];
/** The items in groups: an object from each key to the items that have it. */
declare function groupBy<T>(items: readonly T[], key: keyof T | ((item: T) => string | number)): Record<string, T[]>;
/** The items without repeats (by `key` when given). */
declare function unique<T>(items: readonly T[], key?: keyof T | ((item: T) => unknown)): T[];
