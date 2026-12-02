// Moves each selected file into a folder named after its extension:
// photo.JPG goes to jpg/photo.JPG, notes.txt to txt/notes.txt. Files
// without an extension and folders stay where they are.
//
// Install:  pnxr plugin install plugins/sort-by-type
// Use:      select files in a panel, press Ctrl+X and pick the command.

if panel == () {
    throw "run this from a panel (Ctrl+X) or with `pnxr plugin run`";
}

let moved = 0;
for item in selection {
    if item.is_dir() || item.ext == "" { continue; }
    let folder = panel.dir(item.ext.to_lower()).make();
    item.move_to(folder);
    moved += 1;
}
log(`moved ${moved} file${if moved == 1 { "" } else { "s" }}`);
