// title: Count lines
// description: Counts the lines of the text files.
let total = 0;
for f in panel.all() {
    if !f.is_dir() && ["txt", "md", "csv"].contains(f.ext) {
        let n = f.lines().len();
        log(`${f.name}: ${n}`);
        total += n;
    }
}
log("total: " + total);
