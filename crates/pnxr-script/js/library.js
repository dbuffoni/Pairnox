// The script library: what a script uses without importing anything. The
// functions are synchronous (a script reads top to bottom, with no `await`)
// and plain: every one is a few lines over the operations of sdk.js, which
// check the permissions in Rust. `pnxr.*` (asynchronous) stays for the
// scripts and plugins written before the library.
"use strict";
((globalThis) => {
  const { ops, text } = globalThis.__pnxr;
  const str = (name, value) => {
    if (typeof value !== "string") throw new TypeError(`${name} must be a string`);
    return value;
  };
  const define = (name, value) =>
    Object.defineProperty(globalThis, name, { value, enumerable: true });

  // ------------------------------------------------------------ paths
  const trimEnd = (p) => p.replace(/\/+$/, "");
  const basename = (p) => trimEnd(str("path", p)).split("/").pop() ?? "";
  const dirname = (p) => {
    const trimmed = trimEnd(str("path", p));
    const at = trimmed.lastIndexOf("/");
    return at <= 0 ? (trimmed.startsWith("/") ? "/" : ".") : trimmed.slice(0, at);
  };
  const ext = (p) => {
    const name = basename(p);
    const at = name.lastIndexOf(".");
    return at <= 0 ? "" : name.slice(at + 1);
  };
  const stem = (p) => {
    const name = basename(p);
    const at = name.lastIndexOf(".");
    return at <= 0 ? name : name.slice(0, at);
  };
  const join = (...parts) =>
    parts
      .filter((part) => part !== "")
      .map((part, i) => (i === 0 ? part.replace(/\/+$/, "") : part.replace(/^\/+|\/+$/g, "")))
      .join("/") || "/";
  define("path", Object.freeze({ join, basename, dirname, ext, stem }));

  // ------------------------------------------------------------ files and folders
  class Item {
    constructor(location, info = null) {
      this.path = str("path", location);
      this._info = info;
    }
    get name() { return basename(this.path); }
    get dir() { return dirname(this.path); }
    exists() { return ops.op_sync_exists(this.path); }
    info() { return (this._info ??= ops.op_sync_stat(this.path)); }
    get size() { return this.info().size; }
    /** Modification time as a Date, or null. */
    get modified() { const m = this.info().modified; return m === null ? null : new Date(m); }
    isDir() { return this.info().kind === "dir"; }
    toString() { return this.path; }
  }

  class File extends Item {
    get stem() { return stem(this.path); }
    get ext() { return ext(this.path); }
    text() { return ops.op_sync_read_text(this.path); }
    lines() { return this.text().split(/\r?\n/); }
    json() { return JSON.parse(this.text()); }
    write(content) { ops.op_sync_write_text(this.path, str("text", content)); return this; }
    writeJson(value) { return this.write(JSON.stringify(value, null, 2) + "\n"); }
    append(content) { return this.write((this.exists() ? this.text() : "") + str("text", content)); }
    /** Copies into the folder `destination`; returns the copy as a File. */
    copyTo(destination, options = {}) {
      const place = typeof destination === "string" ? destination : destination.path;
      ops.op_sync_copy([this.path], place, options.conflict ?? "fail");
      return new File(join(place, this.name));
    }
    /** Moves into the folder `destination` (in the same location: a rename). */
    moveTo(destination) {
      const place = typeof destination === "string" ? destination : destination.path;
      const target = join(place, this.name);
      ops.op_sync_rename(this.path, target);
      return new File(target);
    }
    /** Gives it another name in the same folder. */
    renameTo(name) {
      const target = join(this.dir, str("name", name));
      ops.op_sync_rename(this.path, target);
      return new File(target);
    }
    remove() { ops.op_sync_remove(this.path); }
    /** The picture's perceptual hash, width and height; null when it is not a picture. */
    image() { return ops.op_sync_image_hash(this.path); }
  }

  class Dir extends Item {
    /** Everything inside, folders first, then by name. */
    list() {
      const items = ops.op_sync_list(this.path).map((e) =>
        e.kind === "dir" ? new Dir(e.path, e) : new File(e.path, e));
      return items.sort((a, b) =>
        (a instanceof Dir ? 0 : 1) - (b instanceof Dir ? 0 : 1) || a.name.localeCompare(b.name));
    }
    files() { return this.list().filter((e) => e instanceof File); }
    dirs() { return this.list().filter((e) => e instanceof Dir); }
    file(name) { return new File(join(this.path, name)); }
    dir(name) { return new Dir(join(this.path, name)); }
    /** Creates the folder when it is not there; returns it. */
    make() { if (!this.exists()) ops.op_sync_mkdir(this.path); return this; }
    /** Everything inside and below, files and folders. */
    all() {
      return this.list().flatMap((e) => (e instanceof Dir ? [e, ...e.all()] : [e]));
    }
    copyTo(destination, options = {}) {
      const place = typeof destination === "string" ? destination : destination.path;
      ops.op_sync_copy([this.path], place, options.conflict ?? "fail");
      return new Dir(join(place, this.name));
    }
    /** Removes the folder and what is inside it. */
    remove() {
      for (const item of this.list()) item.remove();
      ops.op_sync_remove(this.path);
    }
  }

  /** The file at `location`. */
  define("file", (location) => new File(location));
  /** The folder at `location`. */
  define("dir", (location) => new Dir(location));
  const context = pnxr.context;
  define("panel", context && context.panel ? new Dir(context.panel) : new Dir("."));
  define("other", context && context.other ? new Dir(context.other) : null);
  const picked = context ? context.selection : [];
  define("selection", Object.freeze(picked.map((p) => {
    const info = ops.op_sync_stat(p);
    return info.kind === "dir" ? new Dir(p, info) : new File(p, info);
  })));
  /** A picture's hash and size (same as `file(path).image()`). */
  define("image", (location) => new File(location).image());
  /** Starts a program named in the permissions and waits for it. */
  define("run", (program, args = [], options = {}) => {
    args.forEach((arg) => str("argument", arg));
    return ops.op_sync_run(str("program", program), args, options.cwd ?? null);
  });

  // ------------------------------------------------------------ messages
  /** Prints a line. */
  define("log", (...values) => ops.op_pnxr_print(values.map(text).join(" ")));
  /** Prints a line that says something is not as expected. */
  define("warn", (...values) => ops.op_pnxr_print("warning: " + values.map(text).join(" ")));
  /** Says how far a long job is. */
  define("progress", (done, total, label = "") =>
    ops.op_pnxr_print(`progress ${done}/${total}${label ? " " + label : ""}`));

  // ------------------------------------------------------------ dates
  const two = (n) => String(n).padStart(2, "0");
  /** `date` as text: YYYY MM DD HH mm ss stand for its parts. */
  const format = (date, pattern = "YYYY-MM-DD") => {
    const d = date instanceof Date ? date : new Date(date);
    const parts = {
      YYYY: String(d.getFullYear()), MM: two(d.getMonth() + 1), DD: two(d.getDate()),
      HH: two(d.getHours()), mm: two(d.getMinutes()), ss: two(d.getSeconds()),
    };
    return pattern.replace(/YYYY|MM|DD|HH|mm|ss/g, (token) => parts[token]);
  };
  define("format", format);
  define("now", () => new Date());
  define("today", () => format(new Date(), "YYYY-MM-DD"));

  // ------------------------------------------------------------ small helpers
  /** Lower case words joined by dashes: "My File (1)" gives "my-file-1". */
  define("slug", (value) =>
    String(value).normalize("NFKD").replace(/[̀-ͯ]/g, "").toLowerCase()
      .replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, ""));
  /** A number as text with leading zeros: pad(7, 3) gives "007". */
  define("pad", (value, width = 2) => String(value).padStart(width, "0"));
  const keyOf = (key) => (typeof key === "function" ? key : (item) => item[key]);
  /** A sorted copy; `key` is a property name or a function. */
  define("sortBy", (items, key, descending = false) => {
    const by = keyOf(key);
    const order = [...items].sort((a, b) => {
      const x = by(a), y = by(b);
      return x < y ? -1 : x > y ? 1 : 0;
    });
    return descending ? order.reverse() : order;
  });
  /** Items in groups: an object from the key to the items that have it. */
  define("groupBy", (items, key) => {
    const by = keyOf(key);
    const groups = {};
    for (const item of items) (groups[by(item)] ??= []).push(item);
    return groups;
  });
  /** The items without repeats (by `key` when given). */
  define("unique", (items, key) => {
    const by = key === undefined ? (x) => x : keyOf(key);
    const seen = new Set();
    return items.filter((item) => {
      const k = by(item);
      if (seen.has(k)) return false;
      seen.add(k);
      return true;
    });
  });

  delete globalThis.__pnxr;
  // Scripts see `pnxr` and these functions, not the runtime's internals.
  delete globalThis.Deno;
})(globalThis);
