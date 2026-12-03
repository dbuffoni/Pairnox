// title: Five biggest files
// description: Prints the five biggest files of the panel and below.
let files = panel.all().filter(|e| !e.is_dir());
let sorted = sort_by(files, |f| f.size, true);
let top = sorted.extract(0, 5);
for f in top {
    log(`${f.name}: ${f.size} bytes`);
}
