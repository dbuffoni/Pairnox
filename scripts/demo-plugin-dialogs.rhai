if confirm("Move the selected files into a new folder?") {
  let name = prompt("Folder name", #{ initial: "photos-2026" });
  let kind = pick("How to sort", ["By date", "By type", "By size"]);
  let v = form(#{ title: "Options", fields: [
    #{ name: "n", type: "text", label: "Files per folder", value: "100" },
    #{ name: "dry", type: "checkbox", label: "Dry run", value: true },
  ] });
  alert(`Done: ${name}, ${kind}`);
}
