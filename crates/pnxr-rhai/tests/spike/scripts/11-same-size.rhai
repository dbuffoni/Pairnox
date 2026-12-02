// title: Same size
// description: Lists files that have the same size.
let groups = group_by(panel.files(), |f| f.size);
for size in groups.keys() {
    let g = groups[size];
    if g.len() > 1 {
        log(`${size}: ${g.map(|f| f.name).join(", ")}`);
    }
}
