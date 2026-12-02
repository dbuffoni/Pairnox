// title: Largest files
// description: Prints the largest files below a folder.
//
//   pnxr run examples/scripts/largest-files.rhai --allow-read ~/Downloads -- ~/Downloads 10

let root = if args.len() > 0 { args[0] } else { "." };
let count = if args.len() > 1 { args[1].parse_int() } else { 10 };

// A fn sees only its parameters: the list it fills is passed in and returned.
fn collect(folder, found, depth) {
    for entry in list(folder) {
        if entry.kind == "dir" && depth < 32 {
            found = collect(entry.path, found, depth + 1);
        } else if entry.kind == "file" {
            found.push(entry);
        }
    }
    found
}

let all = sort_by(collect(root, [], 0), |f| -f.size);
let shown = if all.len() < count { all.len() } else { count };
for i in 0..shown {
    let file = all[i];
    let tenths = (file.size * 10 + 524288) / 1048576; // MiB with one decimal
    log(`${tenths / 10}.${tenths % 10} MiB  ${file.path}`);
}
