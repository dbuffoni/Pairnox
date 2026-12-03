// title: Remove empty files
// description: Removes empty files from the panel.
let removed = 0;
for f in panel.files() {
    if f.size == 0 {
        f.remove();
        removed += 1;
    }
}
log(`removed ${removed} empty files`);
