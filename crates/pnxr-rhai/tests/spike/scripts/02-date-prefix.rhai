// title: Date prefix
// description: Prefixes each file with its modification date.
for f in panel.files() {
    let d = format_date(f.modified, "YYYY-MM-DD");
    f.rename_to(`${d}-${f.name}`);
    log(`renamed ${f.name}`);
}
