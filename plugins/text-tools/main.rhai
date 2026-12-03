// text-tools: provides the function text.stats(path) and shows how a plugin
// uses a function (here its own) with call_api.
//
// A function runs as the command "api:NAME". Its arguments are in
// context.api.args and its answer goes to reply(). It may read only what
// both this plugin (permissions in plugin.json) and the caller may read.

fn stats_of(path) {
    let text = read_text(path);
    let lines = text.split("\n");
    // A final newline does not start another line.
    let count = if text == "" { 0 } else if text.ends_with("\n") { lines.len() - 1 } else { lines.len() };
    #{ lines: count, words: text.split().len(), chars: text.len() }
}

if context.command == "api:text.stats" {
    reply(stats_of(context.api.args[0]));
} else {
    for item in selection {
        if item.is_dir() {
            continue;
        }
        let s = call_api("text.stats", [item.path]);
        log(`${item.name}: ${s.lines} lines, ${s.words} words, ${s.chars} characters`);
    }
}
