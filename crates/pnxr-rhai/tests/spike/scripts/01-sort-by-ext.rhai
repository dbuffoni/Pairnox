// title: Sort by extension
// description: Moves each file of the panel into a folder named after its extension.
for f in panel.files() {
    if f.ext == "" { continue; }
    let target = panel.dir(f.ext.to_lower()).make();
    f.move_to(target);
    log(`${f.name} -> ${target.name}`);
}
