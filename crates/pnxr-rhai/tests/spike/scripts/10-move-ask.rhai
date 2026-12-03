// title: Move selection to folder
// description: Asks for a folder name and moves the selection there.
let name = prompt("Folder name?");
if name == () { return; }
if confirm(`Move ${selection.len()} items to ${name}?`) {
    let target = panel.dir(name).make();
    for item in selection {
        item.move_to(target);
    }
}
