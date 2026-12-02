// title: CSV report
// description: Writes report.csv with the name and size of every file.
let lines = ["name,size"];
for f in panel.files() {
    lines.push(f.name + "," + f.size);
}
panel.file("report.csv").write(lines.join("\n") + "\n");
log("wrote report.csv");
