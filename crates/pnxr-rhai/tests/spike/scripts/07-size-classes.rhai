// title: Sort by size
// description: Puts files into small, medium and big folders.
fn class_of(size) {
    if size < 1000 { "small" } else if size < 50000 { "medium" } else { "big" }
}
for f in panel.files() {
    let c = class_of(f.size);
    f.move_to(panel.dir(c).make());
}
log("done");
