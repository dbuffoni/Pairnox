// title: Copy PDFs
// description: Copies every PDF of the panel (and below) to the other panel.
let count = 0;
for f in panel.all() {
    if !f.is_dir() && f.ext.to_lower() == "pdf" {
        f.copy_to(other);
        count += 1;
    }
}
log(`copied ${count} PDFs`);
