// random-file: a template plugin.
//
// It creates one file in the active panel, with a random format (json, xml,
// txt or png) and random content, and prints what it made. Copy this folder,
// rename it and replace the parts marked TEMPLATE with your own work.
//
// A plugin is a folder with two files:
//   plugin.json  what the plugin is called, which commands it adds to the
//                Ctrl+X / F9 list, which locations it may touch (permissions)
//                and its limits.
//   main.rhai    this script (Rhai, https://rhai.rs). Pairnox runs it once per
//                command. There are no imports and no network: only the API
//                (`pnxr run --types` prints every function with its comments).
//
// Try it without touching your files:
//   pnxr test plugins/random-file
// Install and use:
//   pnxr plugin install plugins/random-file
//   then press Ctrl+X (or F9) in a panel and pick "Create a file with random content".

// ---- 1. What is this run about? -------------------------------------------
// `context` says which command was picked (`command`, the `id` in
// plugin.json), the two panels' folders and the selected entries. `panel` and
// `other` are the folders themselves; they are () when the script is run with
// `pnxr run` and not from a panel.
if panel == () {
    throw "run this from a panel (Ctrl+X) or with `pnxr plugin run`";
}

// TEMPLATE: plugins with several commands branch on `context.command` here.
if context.command != "create" {
    throw `unknown command: ${context.command}`;
}

// ---- 2. Small helpers ------------------------------------------------------
// A `fn` sees only its parameters: pass what it needs.
fn pick(items) { items[random(items.len())] }
fn word() {
    pick(["alpha", "bravo", "cedar", "delta", "ember", "falcon", "garnet", "harbor", "iris", "juniper"])
}

// ---- 3. One generator per format ------------------------------------------
// Each returns the file content: text for text formats, a blob for binary
// ones. TEMPLATE: add your own formats here and list them in `formats` below.

fn make_json() {
    let item = #{ id: random(100000), name: word(), tags: [word(), word()], active: random(2) == 0 };
    item.to_json() + "\n"
}

fn make_xml() {
    `<?xml version="1.0" encoding="UTF-8"?>\n<item id="${random(100000)}">\n  <name>${word()}</name>\n  <value>${random(1000)}</value>\n</item>\n`
}

fn make_txt() {
    let words = [];
    for i in 0..12 { words.push(word()); }
    words.join(" ") + "\n"
}

// A PNG is a signature followed by chunks (length, type, data, CRC-32). This
// one is a 16x16 image of random coloured blocks, with its pixels stored
// uncompressed inside the zlib stream, so no compression library is needed.
fn crc32(bytes) {
    let c = 0xffffffff;
    for i in 0..bytes.len() {
        c ^= bytes[i];
        for k in 0..8 {
            c = if (c & 1) == 1 { 0xedb88320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    c ^ 0xffffffff
}

fn u32(n) { blob_of([(n >> 24) & 255, (n >> 16) & 255, (n >> 8) & 255, n & 255]) }
fn blob_of(numbers) { let out = blob(); for n in numbers { out.push(n); } out }

fn chunk(kind, data) {
    let name = blob_of(kind.to_chars().map(|c| c.to_int()));
    let body = blob(); body.append(name); body.append(data);
    let out = blob();
    out.append(u32(data.len()));
    out.append(body);
    out.append(u32(crc32(body)));
    out
}

fn make_png() {
    let size = 16;
    let block = 4; // pixels per coloured block
    let per_row = size / block;
    let colours = [];
    for i in 0..(per_row * per_row) { colours.push([random(256), random(256), random(256)]); }
    // Raw image data: each row starts with filter byte 0, then R G B per pixel.
    let raw = blob();
    for y in 0..size {
        raw.push(0);
        for x in 0..size {
            for v in colours[(y / block) * per_row + (x / block)] { raw.push(v); }
        }
    }
    // zlib wrapper around one "stored" (uncompressed) deflate block + Adler-32.
    let a = 1;
    let b = 0;
    for i in 0..raw.len() {
        a = (a + raw[i]) % 65521;
        b = (b + a) % 65521;
    }
    let len = raw.len();
    let zlib = blob_of([0x78, 0x01, 0x01, len & 255, len >> 8, (len ^ 0xffff) & 255, ((len ^ 0xffff) >> 8) & 255]);
    zlib.append(raw);
    zlib.append(u32((b << 16) | a));
    let header = blob(); header.append(u32(size)); header.append(u32(size));
    header.append(blob_of([8, 2, 0, 0, 0])); // 8 bits, RGB
    let png = blob_of([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
    png.append(chunk("IHDR", header));
    png.append(chunk("IDAT", zlib));
    png.append(chunk("IEND", blob()));
    png
}

// ---- 4. Choose a format and a name that is free ---------------------------
let extension = pick(["json", "xml", "txt", "png"]);

let path = "";
loop {
    // join builds paths for any location (local, sftp://, zip://...).
    path = join(panel.path, `random-${random(100000)}.${extension}`);
    if !exists(path) { break; }
}

// ---- 5. Write the file -----------------------------------------------------
// write_text for text, write_bytes for binary content. Both need the `write`
// permission for this folder, which plugin.json asks for as "$PANEL".
if extension == "json" { write_text(path, make_json()); }
else if extension == "xml" { write_text(path, make_xml()); }
else if extension == "txt" { write_text(path, make_txt()); }
else { write_bytes(path, make_png()); }

// Anything logged is shown to the user when the command ends.
log(`created ${basename(path)}`);
