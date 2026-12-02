// title: Backup selection
// description: Copies the selection into a folder named backup-DATE in the other panel.
let backup = other.dir("backup-" + today()).make();
for item in selection {
    item.copy_to(backup);
}
log("backed up " + selection.len() + " items to " + backup.path);
