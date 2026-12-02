// title: Slug names
// description: Renames files to lower-case names with dashes.
for f in panel.files() {
    let new_name = slug(f.stem) + "." + f.ext.to_lower();
    if new_name != f.name {
        f.rename_to(new_name);
        log(f.name + " => " + new_name);
    }
}
