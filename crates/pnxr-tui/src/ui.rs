//! Drawing the [`App`] with ratatui. Nothing here changes application
//! state except the scroll offsets and page size the renderer measures.

use pnxr_config::Category;
use pnxr_panel::format::local_time;
use pnxr_panel::{PARENT, SideId};
use pnxr_transfer::JobState;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph, Wrap};

use pnxr_frontend::about;
use pnxr_frontend::commands::CommandPalette;
use pnxr_frontend::drives::drive_label;
use pnxr_frontend::filter_bar::FilterOption;
use pnxr_frontend::form::{ControlView, FormView};
use pnxr_frontend::icons::icon_for;
use pnxr_frontend::preview::Zoom;
use pnxr_frontend::view::{
    column_headers, commands_view, describe, entry_details, git_mark, git_of, job_how, job_line,
    job_route, jobs_progress, jobs_summary, key_bar_label, key_bar_name, key_bar_narrow,
    panel_footer, scroll_offset, size_text, tab_title,
};
use pnxr_frontend::{
    Accent, App, ChooseDialog, ChoosePurpose, Hit, InputDialog, Overlay, PaneArea, Target,
    TextField, Viewer, display_location, side_index,
};

const SIZE_WIDTH: usize = 9;
const DATE_WIDTH: usize = 16;

fn bold() -> Style {
    Style::new().add_modifier(Modifier::BOLD)
}

/// Secondary text (footers, the info line, headers, the inactive panel):
/// the terminal's own text colour, dimmed. A fixed grey cannot be readable on
/// both a dark and a light terminal ("bright black" is nearly invisible on
/// many dark themes); the dimmed default always keeps the contrast the
/// user's theme gives its text.
fn dim() -> Style {
    Style::new().add_modifier(Modifier::DIM)
}

/// A field's text from character `first`, `width` characters of it, padded
/// with spaces, the selected characters (`sel`, as character places in the
/// whole text) in the selection colour.
fn field_spans(
    chars: &[char],
    first: usize,
    width: usize,
    sel: Option<(usize, usize)>,
    base: Style,
) -> Vec<Span<'static>> {
    let mut shown: Vec<char> = chars.iter().skip(first).take(width).copied().collect();
    shown.resize(width.max(shown.len()), ' ');
    let (a, b) = match sel {
        Some((a, b)) if b > a => {
            (a.saturating_sub(first).min(shown.len()), b.saturating_sub(first).min(shown.len()))
        }
        _ => (0, 0),
    };
    let text = |part: &[char]| part.iter().collect::<String>();
    if a == b {
        return vec![Span::styled(text(&shown), base)];
    }
    let marked = Style::new().bg(Color::Blue).fg(Color::White);
    vec![
        Span::styled(text(&shown[..a]), base),
        Span::styled(text(&shown[a..b]), marked),
        Span::styled(text(&shown[b..]), base),
    ]
}

fn highlight() -> Style {
    Style::new().add_modifier(Modifier::REVERSED)
}

/// Draws the whole screen.
pub fn draw(frame: &mut Frame, app: &mut App) {
    crate::graphics::use_setting(app.context().config.viewer.terminal_images);
    app.clear_hits();
    // Documents are laid out for the width they get: the whole screen in
    // the viewer, one panel in the quick view (both inside a border).
    let width = frame.area().width as usize;
    app.columns = width.saturating_sub(2);
    if let Some(Overlay::Viewer(viewer)) = &mut app.overlay {
        viewer.layout(width.saturating_sub(2));
    }
    if let Some(Some(viewer)) = &mut app.quick_view {
        viewer.layout((width / 2).saturating_sub(2));
    }
    // The text window takes the whole screen: its box, a line for the name
    // of a new file, and the line at the bottom for questions and news.
    app.text_view = match &mut app.overlay {
        Some(Overlay::Text(w)) => {
            let height = frame.area().height as usize;
            let rows = height.saturating_sub(3 + usize::from(w.is_new()));
            Some(w.view(rows, width.saturating_sub(2)))
        }
        _ => None,
    };
    if let Some(Overlay::Form(dialog)) = &mut app.overlay {
        dialog.form.set_code_size(
            (frame.area().height as usize).saturating_sub(12).max(4),
            width.saturating_sub(6),
        );
    }
    // A line for the transfers, only while there are some.
    let progress = jobs_progress(&app.jobs, app);
    let [panels, transfers, status, keys] = Layout::vertical([
        Constraint::Min(3),
        Constraint::Length(u16::from(progress.is_some())),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(frame.area());
    let [left, right] =
        Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)]).areas(panels);

    let active = app.workspace.active_side();
    let min_rows = app.context().config.panels.min_rows.max(4);
    // What each side shows: its panels stacked (as many as fit) or its
    // one visible panel. The quick view takes the place of the whole side.
    let mut stacks = [None, None];
    for (side, area) in [(SideId::Left, left), (SideId::Right, right)] {
        let quick = side != active && app.quick_view.is_some();
        let state = app.workspace.side_mut(side);
        if !quick && state.mode() == pnxr_panel::SideMode::Stacked && state.tabs().len() > 1 {
            stacks[side_index(side)] = Some(state.stack(area.height, min_rows));
        }
    }
    // With more than one panel shown anywhere, the panel a copy goes to
    // by default is marked.
    let crowded = stacks.iter().flatten().any(|layout| layout.shown() > 1);
    let target = crowded.then(|| (active.other(), app.workspace.side(active.other()).active_tab()));
    for (side, area) in [(SideId::Left, left), (SideId::Right, right)] {
        if side != active && app.quick_view.is_some() {
            draw_quick_view(frame, app, area);
            if let Some(Some(viewer)) = &app.quick_view
                && viewer.can_select()
            {
                let inner = Block::bordered().inner(area);
                app.hits.push(Hit::new(
                    inner.x,
                    inner.y,
                    inner.width,
                    inner.height,
                    Target::ViewerText { quick: true },
                ));
            }
        } else if let Some(layout) = &stacks[side_index(side)] {
            let mut top = area.y;
            for (offset, height) in layout.heights.iter().enumerate() {
                let index = layout.first + offset;
                let part = Rect::new(area.x, top, area.width, *height);
                let places = StackPlace {
                    index,
                    total: layout.total,
                    above: if offset == 0 { layout.hidden_above() } else { 0 },
                    below: if offset + 1 == layout.shown() { layout.hidden_below() } else { 0 },
                };
                let marked = target == Some((side, index));
                draw_panel(frame, app, side, index, Some(places), marked, part);
                top += height;
            }
        } else {
            let index = app.workspace.side(side).active_tab();
            let marked = target == Some((side, index));
            draw_panel(frame, app, side, index, None, marked, area);
        }
    }
    if let Some(progress) = progress {
        draw_transfers(frame, app, progress, transfers);
    }
    draw_status(frame, app, status);
    draw_key_bar(frame, app, keys);

    if let Some(overlay) = &app.overlay {
        match overlay {
            Overlay::Help => draw_help(frame, app),
            Overlay::Commands(palette) => {
                let hits = draw_commands(frame, app, palette);
                app.hits.extend(hits);
            }
            Overlay::Input(dialog) => {
                let hint = app.with_back(dialog.hint());
                let mut scroll = app.dialog_scroll;
                let hits = draw_input(frame, dialog, &hint, &mut scroll);
                app.dialog_scroll = scroll;
                app.hits.extend(hits);
            }
            Overlay::Confirm(dialog) => {
                let hint = app.with_back(dialog.hint());
                let mut scroll = app.dialog_scroll;
                draw_text(frame, &dialog.title, &dialog.lines, false, false, &hint, &mut scroll);
                app.dialog_scroll = scroll;
            }
            Overlay::Choose(dialog) => {
                let (page, hits) =
                    draw_choose(frame, dialog, &app.with_back(dialog.shown_footer()));
                app.page = page;
                app.hits.extend(hits);
            }
            Overlay::Message(dialog) if !dialog.is_log() => {
                let hint = app.with_back(dialog.hint());
                let mut scroll = app.dialog_scroll;
                if dialog.help {
                    // The common help format: key table and paragraphs.
                    let width = box_width(frame.area()).saturating_sub(4) as usize;
                    let page = pnxr_frontend::help_page::render_text(&dialog.lines, width);
                    draw_text(frame, &dialog.title, &page, false, true, &hint, &mut scroll);
                } else {
                    draw_text(
                        frame,
                        &dialog.title,
                        &dialog.lines,
                        dialog.logo,
                        false,
                        &hint,
                        &mut scroll,
                    );
                }
                app.dialog_scroll = scroll;
            }
            Overlay::Message(dialog) => {
                let mut lines: Vec<Line> =
                    dialog.lines.iter().map(|l| Line::raw(l.as_str())).collect();
                lines.push(Line::raw(""));
                lines.push(Line::styled(app.with_back(dialog.hint()), dim()));
                // A log keeps one size while lines are added to it.
                let log_rows = (dialog.busy || dialog.lines.len() > 10)
                    .then(|| frame.area().height.saturating_sub(6).min(22) as usize);
                draw_box_fixed(frame, &dialog.title, lines, log_rows);
            }
            Overlay::Text(_) => {
                if let Some(view) = &app.text_view {
                    draw_text_window(frame, view, frame.area());
                }
            }
            Overlay::Viewer(viewer) => {
                let page = draw_viewer(frame, viewer, frame.area());
                app.page = page;
                if viewer.can_select() {
                    let inner = Block::bordered().inner(frame.area());
                    app.hits.push(Hit::new(
                        inner.x,
                        inner.y,
                        inner.width,
                        inner.height,
                        Target::ViewerText { quick: false },
                    ));
                }
            }
            Overlay::Jobs(view) => {
                let hits = draw_jobs(frame, app, view.cursor);
                app.hits.extend(hits);
            }
            Overlay::Settings(screen) => {
                let hits = draw_settings(frame, app, screen);
                app.hits.extend(hits);
            }
            Overlay::Form(dialog) => {
                let hits = draw_form(frame, &dialog.form.view());
                app.hits.extend(hits);
            }
        }
    }
    if let Some(conflict) = app.pending_conflict() {
        let lines = vec![
            Line::raw(format!("{} already exists.", display_location(&conflict.destination))),
            Line::raw(""),
            Line::raw(format!("  Existing: {}", describe(&conflict.destination_entry))),
            Line::raw(format!("  New:      {}", describe(&conflict.source_entry))),
            Line::raw(""),
            Line::styled(
                shrink_hint(
                    &pnxr_frontend::hints::conflict(),
                    box_width(frame.area()) as usize - 4,
                ),
                dim(),
            ),
        ];
        draw_box(frame, "File exists", lines);
    }
}

// ---------------------------------------------------------------- panels

/// Where a stacked panel stands in its side.
#[derive(Debug, Clone, Copy)]
struct StackPlace {
    /// Its place in the list, from 0.
    index: usize,
    /// How many panels the side has.
    total: usize,
    /// Panels hidden above (only on the first one shown).
    above: usize,
    /// Panels hidden below (only on the last one shown).
    below: usize,
}

/// One panel. `index` is its place in the list of its side; `stack` says so
/// when the side shows several panels at once; `marked` is the panel a copy
/// goes to by default.
fn draw_panel(
    frame: &mut Frame,
    app: &mut App,
    side: SideId,
    index: usize,
    stack: Option<StackPlace>,
    marked: bool,
    area: Rect,
) {
    app.add_pane_area(PaneArea {
        side,
        index,
        x: area.x,
        y: area.y,
        width: area.width,
        height: area.height,
    });
    let side_state = app.workspace.side(side);
    // The panel in focus, and the one a side keeps in front. The state the
    // window keeps per side (git, scroll, the folder text, the columns of
    // plugins) belongs to the second one; the other stacked panels show
    // their listing without it.
    let in_front = index == side_state.active_tab();
    let is_active = app.workspace.active_side() == side && in_front;
    let git = if in_front { git_of(app, side) } else { None };
    let side_state = app.workspace.side(side);
    let panel = &side_state.tabs()[index];
    let border = if is_active { Style::new().fg(Color::Cyan) } else { dim() };

    let mut block = Block::bordered().border_style(border).title(Line::styled(
        format!(
            " {}[{}] {}{}{} ",
            if marked { "→ " } else { "" },
            drive_label(&app.context().config, panel.location()),
            git.as_ref().map(|g| format!("⎇ {}  ", g.summary())).unwrap_or_default(),
            pnxr_frontend::drives::panel_location(&app.context().config, panel.location()),
            if panel.is_branch() { "  (flat)" } else { "" }
        ),
        bold(),
    ));
    if let Some(place) = stack {
        let up = if place.above > 0 { format!("▲{} ", place.above) } else { String::new() };
        let down = if place.below > 0 { format!(" ▼{}", place.below) } else { String::new() };
        let text = format!(" {up}{}/{}{down} ", place.index + 1, place.total);
        block = block.title_top(
            Line::styled(text, if is_active { highlight() } else { dim() }).right_aligned(),
        );
    } else if side_state.tabs().len() > 1 {
        let spans: Vec<Span> = side_state
            .tabs()
            .iter()
            .enumerate()
            .map(|(i, tab)| {
                let text = format!(" {}:{} ", i + 1, tab_title(tab));
                if i == side_state.active_tab() {
                    Span::styled(text, highlight())
                } else {
                    Span::raw(text)
                }
            })
            .collect();
        block = block.title_top(Line::from(spans).right_aligned());
    }
    block = block.title_bottom(Line::styled(format!(" {} ", panel_footer(panel)), dim()));

    let mut inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.height < 2 || inner.width < 8 {
        return;
    }
    // The quick filter bar takes the first row inside the panel it filters.
    let bar_rows = if is_active && in_front {
        match app.filter_bar().filter(|bar| bar.target.1 == index).map(|bar| bar.view()) {
            Some(view) if inner.height > 3 => {
                let row = Rect::new(inner.x, inner.y, inner.width, 1);
                let hits = draw_filter_bar(frame, &view, row);
                app.hits.extend(hits);
                inner = Rect::new(inner.x, inner.y + 1, inner.width, inner.height - 1);
                1
            }
            _ => 0,
        }
    } else {
        0
    };

    let width = inner.width as usize;
    let show_date = width >= 40;
    // Two columns for the git mark when the folder is in a repository.
    let mark_width = if git.is_some() { 2 } else { 0 };
    // Two more for the icon of the kind of file.
    let icon_width = if app.context().config.panels.icons { 2 } else { 0 };
    let mut name_width = width
        .saturating_sub(SIZE_WIDTH + 1 + mark_width + icon_width)
        .saturating_sub(if show_date { DATE_WIDTH + 1 } else { 0 });
    // The flat view gives a third of the name column to the folder.
    // Columns of plugins come out of the name column, which keeps
    // at least 16 characters; the ones that do not fit are left out.
    let mut plugin_heads: Vec<pnxr_frontend::ColumnHead> = Vec::new();
    let heads: &[pnxr_frontend::ColumnHead] = if in_front { app.plugin_columns(side) } else { &[] };
    for head in heads {
        let used: usize = plugin_heads.iter().map(|h| h.width + 1).sum();
        if name_width >= used + head.width + 1 + 16 {
            plugin_heads.push(head.clone());
        }
    }
    let plugin_width: usize = plugin_heads.iter().map(|h| h.width + 1).sum();
    name_width = name_width.saturating_sub(plugin_width);
    let folder_width = if panel.is_branch() { (name_width / 3).clamp(0, 28) } else { 0 };
    name_width = name_width.saturating_sub(folder_width + usize::from(folder_width > 0));
    let [name_title, size_title, date_title] = column_headers(panel.sort());
    let header = format!(
        "{}{} {}{}{:>SIZE_WIDTH$}{}",
        " ".repeat(mark_width),
        fit(&name_title, name_width),
        if folder_width > 0 { format!("{} ", fit("Folder", folder_width)) } else { String::new() },
        plugin_heads.iter().map(|h| format!("{} ", fit(&h.title, h.width))).collect::<String>(),
        size_title,
        if show_date { format!(" {:<DATE_WIDTH$}", date_title) } else { String::new() }
    );
    // The text of pnxr_folder.md, at most a third of the panel.
    let note = if in_front {
        pnxr_frontend::view::folder_text_lines(app, side, width, (inner.height as usize / 3).max(2))
    } else {
        Vec::new()
    };
    let note_rows = if note.is_empty() { 0 } else { note.len() + 1 };
    let rows = (inner.height as usize - 1).saturating_sub(note_rows).max(1);
    let slot = side_index(side);
    let cursor = panel.cursor();
    let offset = if in_front {
        app.note_rows[slot] = note_rows + bar_rows;
        let offset = scroll_offset(app.scroll[slot], cursor, rows, panel.entries().len());
        app.scroll[slot] = offset;
        offset
    } else {
        scroll_offset(0, cursor, rows, panel.entries().len())
    };
    if is_active {
        app.page = rows;
    }

    let mut lines: Vec<Line> = note.iter().map(rich_line).collect();
    if !note.is_empty() {
        lines.push(Line::styled("─".repeat(width), dim()));
    }
    lines.push(Line::styled(header, dim().add_modifier(Modifier::UNDERLINED)));
    if let Some(error) = panel.error().filter(|_| panel.entries().is_empty()) {
        lines.push(Line::styled(error.to_owned(), Style::new().fg(Color::Red)));
    }
    for (i, entry) in panel.entries().iter().enumerate().skip(offset).take(rows) {
        let mut name = entry.name.clone();
        let mut folder = String::new();
        if panel.is_branch()
            && entry.name != PARENT
            && let Some((parents, file)) = entry.name.rsplit_once('/')
        {
            folder = parents.to_owned();
            name = file.to_owned();
        }
        if entry.is_dir() && entry.name != PARENT {
            name.push('/');
        }
        let size = size_text(entry, app.context().config.panels.human_sizes);
        let date = if show_date {
            format!(" {:<DATE_WIDTH$}", entry.modified.map(local_time).unwrap_or_default())
        } else {
            String::new()
        };
        let mark = if mark_width > 0 {
            format!("{:<1} ", git_mark(git.as_deref(), &entry.name))
        } else {
            String::new()
        };
        let name_text = format!("{} ", fit(&name, name_width));
        // The deepest folders are the useful end of a long path.
        let folder_text = if folder_width > 0 {
            format!("{} ", fit_end(&folder, folder_width))
        } else {
            String::new()
        };
        let cells = app.plugin_cells(side, &entry.name);
        let plugin_text: String = plugin_heads
            .iter()
            .enumerate()
            .map(|(i, h)| format!("{} ", fit(cells.get(i).map_or("", String::as_str), h.width)))
            .collect();
        let rest = format!("{plugin_text}{:>SIZE_WIDTH$}{date}", size);

        let mut style = Style::new();
        if entry.is_dir() {
            style = style.add_modifier(Modifier::BOLD);
        }
        if entry.is_hidden() {
            style = style.add_modifier(Modifier::DIM);
        }
        if panel.is_missing(&entry.name) {
            // Present here, absent in the other panel: light red.
            style = style.fg(Color::Rgb(0xff, 0x8a, 0x8a)).add_modifier(Modifier::BOLD);
        } else if panel.is_selected(&entry.name) {
            style = style.fg(Color::Rgb(0x6f, 0xa3, 0xff)).add_modifier(Modifier::BOLD);
        }
        if i == cursor {
            style = if is_active {
                style.add_modifier(Modifier::REVERSED)
            } else {
                style.add_modifier(Modifier::UNDERLINED)
            };
        }
        let mut spans = vec![Span::styled(mark, style)];
        if icon_width > 0 && entry.name != PARENT {
            let icon = icon_for(entry);
            let mut colour = style;
            if i != cursor && !panel.is_selected(&entry.name) {
                colour = colour.fg(hex_colour(icon.color));
            }
            // The icon sits after the git mark, before the name.
            spans.push(Span::styled(format!("{} ", icon.shape.glyph()), colour));
        } else if icon_width > 0 {
            spans.push(Span::styled("  ", style));
        }
        spans.push(Span::styled(name_text, style));
        if !folder_text.is_empty() {
            spans.push(Span::styled(folder_text, if i == cursor { style } else { dim() }));
        }
        spans.push(Span::styled(rest, style));
        let line = Line::from(spans);
        lines.push(line);
    }
    if panel.is_loading() && panel.entries().is_empty() {
        lines.push(Line::styled("loading…", dim()));
    }
    frame.render_widget(Paragraph::new(lines), inner);
}

/// The quick filter bar: the label, the field and the two options, in one
/// row. Returns where a click does something.
fn draw_filter_bar(
    frame: &mut Frame,
    view: &pnxr_frontend::filter_bar::FilterBarView,
    area: Rect,
) -> Vec<Hit> {
    let width = area.width as usize;
    let long = width >= 52;
    let label = if long { "Filter: " } else { "Filter " };
    let regex = format!("[{}] Regex", if view.regex { 'x' } else { ' ' });
    let kinds = if long { format!("Show: {}", view.kinds) } else { view.kinds.clone() };
    let right_width = regex.chars().count() + 2 + kinds.chars().count();
    let label_width = label.chars().count();
    let field_width = width.saturating_sub(label_width + right_width + 2).max(4);
    let mut field = TextField::new(&view.text);
    field.set_cursor(view.cursor);
    let (shown, cursor) = field_window(&field, field_width);
    let mut field_style = Style::new().add_modifier(Modifier::UNDERLINED);
    if !view.error.is_empty() {
        field_style = field_style.fg(Color::Red);
    }
    let line = Line::from(vec![
        Span::styled(label, bold()),
        Span::styled(format!("{shown:<field_width$}"), field_style),
        Span::raw("  "),
        Span::styled(regex.clone(), if view.regex { bold() } else { Style::new() }),
        Span::raw("  "),
        Span::styled(kinds.clone(), if view.kinds == "all" { Style::new() } else { bold() }),
    ]);
    frame.render_widget(Paragraph::new(line), area);
    frame.set_cursor_position(Position::new(
        area.x + (label_width + cursor.min(field_width - 1)) as u16,
        area.y,
    ));
    let regex_at = area.x + (label_width + field_width + 2) as u16;
    let kinds_at = regex_at + regex.chars().count() as u16 + 2;
    vec![
        Hit::new(
            area.x + label_width as u16,
            area.y,
            field_width as u16,
            1,
            Target::BarField { skip: view.cursor.saturating_sub(cursor) },
        ),
        Hit::new(
            regex_at,
            area.y,
            regex.chars().count() as u16,
            1,
            Target::BarOption(FilterOption::Regex),
        ),
        Hit::new(
            kinds_at,
            area.y,
            kinds.chars().count() as u16,
            1,
            Target::BarOption(FilterOption::Kinds),
        ),
    ]
}

/// The terminal colour for a `#rrggbb` string.
fn hex_colour(hex: &str) -> Color {
    let channel = |range: std::ops::Range<usize>| {
        hex.get(range).and_then(|c| u8::from_str_radix(c, 16).ok()).unwrap_or(128)
    };
    Color::Rgb(channel(1..3), channel(3..5), channel(5..7))
}

/// Pads or cuts `text` to exactly `width` characters (cut text ends in `…`).
pub fn fit(text: &str, width: usize) -> String {
    let count = text.chars().count();
    if count <= width {
        return format!("{text:<width$}");
    }
    if width == 0 {
        return String::new();
    }
    let mut cut: String = text.chars().take(width - 1).collect();
    cut.push('…');
    cut
}

/// A line of key hints that fits `width` columns: the lowest priority parts
/// go first, the main action and Esc stay (`hints::fit`).
pub fn shrink_hint(hint: &str, width: usize) -> String {
    pnxr_frontend::hints::fit(hint, width)
}

/// `text` padded to `width`, or cut at the start with `…` when longer (the
/// end of a folder path is the part that tells folders apart).
fn fit_end(text: &str, width: usize) -> String {
    let count = text.chars().count();
    if count <= width {
        return format!("{text:<width$}");
    }
    if width == 0 {
        return String::new();
    }
    let tail: String = text.chars().skip(count - (width - 1)).collect();
    format!("…{tail}")
}

fn draw_quick_view(frame: &mut Frame, app: &App, area: Rect) {
    let actual = app.context().config.viewer.quick_actual_size;
    let mut block = Block::bordered().border_style(dim()).title(" Quick view ");
    if let Some(Some(viewer)) = &app.quick_view {
        let mut info = viewer.info();
        if actual && viewer.shows_image() {
            info = format!("{info}  ·  own size");
        }
        if !info.is_empty() {
            block = block.title_bottom(Line::styled(format!(" {info} "), dim()));
        }
    }
    let inner = block.inner(area);
    frame.render_widget(block, area);
    match &app.quick_view {
        Some(Some(viewer)) => draw_content(frame, viewer, inner, actual),
        _ => frame.render_widget(
            Paragraph::new(Line::styled("Move the cursor to a file to preview it", dim())),
            inner,
        ),
    }
}

// ------------------------------------------------------- status and keys

/// A thin bar and the numbers of the running transfers.
fn draw_transfers(frame: &mut Frame, app: &App, progress: f64, area: Rect) {
    let width = (area.width as usize / 4).clamp(10, 40);
    let filled = ((progress * width as f64).round() as usize).min(width);
    let line = Line::from(vec![
        Span::styled("━".repeat(filled), Style::new().fg(Color::Cyan)),
        Span::styled("─".repeat(width - filled), dim()),
        Span::raw("  "),
        Span::styled(
            jobs_summary(&app.jobs, app).unwrap_or_default(),
            Style::new().fg(Color::Cyan),
        ),
    ]);
    frame.render_widget(Paragraph::new(line), area);
}

fn draw_status(frame: &mut Frame, app: &App, area: Rect) {
    let (text, style) = match app.status() {
        Some(status) if status.error => (status.text.clone(), Style::new().fg(Color::Red)),
        Some(status) => (status.text.clone(), Style::new()),
        None if app.filter_bar_hint().is_some() => {
            (app.filter_bar_hint().unwrap_or_default(), dim())
        }
        None => (
            entry_details(
                app.workspace.active(),
                git_of(app, app.workspace.active_side()).as_deref(),
            ),
            dim(),
        ),
    };
    let line = Line::from(Span::styled(fit(&text, area.width as usize), style));
    frame.render_widget(Paragraph::new(line), area);
}

/// The columns of each label on the key bar: as many as fit (up to the 8 of
/// the longest short name), five on a narrow screen where the shorter
/// `narrow` names are used. With the "F" and the number in front, ten
/// labels of six letters fit 91 columns.
fn key_bar_width(columns: usize) -> usize {
    let fits = |width: usize| 9 * (2 + width + 1) + (3 + width + 1) <= columns;
    (6..=8).rev().find(|w| fits(*w)).unwrap_or(5)
}

fn draw_key_bar(frame: &mut Frame, app: &App, area: Rect) {
    let mut spans = Vec::new();
    for n in 1..=10u8 {
        let width = key_bar_width(area.width as usize);
        let label = if width < 6 { key_bar_narrow(app, n) } else { key_bar_label(app, n) };
        let label = fit(&label, width).trim_end().to_owned();
        spans.push(Span::styled(key_bar_name(app, n), dim()));
        // The terminal's own colours, swapped: always readable, on dark and
        // on light themes (black on bright cyan was harsh).
        spans.push(Span::styled(
            format!("{label:<width$}"),
            Style::new().add_modifier(Modifier::REVERSED),
        ));
        spans.push(Span::raw(" "));
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

// --------------------------------------------------------------- overlays

/// A `width` × `height` rectangle centered in `area` (clamped to it).
pub fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    }
}

/// The width of a message or question: most of the screen, so a long path
/// or log line fits and the window does not change size with its text.
fn box_width(screen: Rect) -> u16 {
    let wide = screen.width.saturating_sub(2);
    (screen.width * 9 / 10).clamp(60.min(wide), 120.min(wide))
}

/// `text` cut into rows of at most `width` characters, at any character
/// (paths have no spaces to break at). A continued row is indented.
pub fn hard_wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(8);
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= width {
        return vec![text.to_owned()];
    }
    let indent = chars.iter().take_while(|c| **c == ' ').count().min(width / 2);
    let mut rows = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        let room = if rows.is_empty() { width } else { width - indent - 2 };
        let end = (at + room).min(chars.len());
        let part: String = chars[at..end].iter().collect();
        rows.push(if rows.is_empty() { part } else { format!("{}{part}", " ".repeat(indent + 2)) });
        at = end;
    }
    rows
}

/// `rows` cut to `room`, scrolled `offset` rows down, with what is out of
/// sight counted in the first and last row. `offset` is kept in range.
fn scrolled_rows<'a>(mut rows: Vec<Line<'a>>, room: usize, offset: &mut usize) -> Vec<Line<'a>> {
    let total = rows.len();
    if total <= room || room < 3 {
        *offset = 0;
        rows.truncate(room);
        return rows;
    }
    // At the end one row counts the earlier lines and the rest are shown.
    *offset = (*offset).min(total - room + 1);
    let start = *offset;
    let mut shown = Vec::with_capacity(room);
    if start > 0 {
        shown.push(Line::styled(format!("… ({start} earlier lines)"), dim()));
    }
    let mut take = room - shown.len();
    let more = total - start > take;
    if more {
        take -= 1;
    }
    shown.extend(rows.drain(start..start + take));
    if more {
        let left = total - start - take;
        shown.push(Line::styled(format!("… ({left} more lines)"), dim()));
    }
    shown
}

/// The widest a paragraph of a message is set, however wide the window.
const PROSE_WIDTH: usize = 72;

/// A line of a message as rows: text breaks between words, and what
/// continues a list item stays under its text. A row of a table (a run of
/// spaces after its start) is cut where the window ends.
fn wrap_message(line: &str, width: usize) -> Vec<String> {
    let text = line.trim_start_matches(' ');
    let indent = line.len() - text.len();
    if text.trim_end().contains("  ") {
        return hard_wrap(line, width);
    }
    let width = width.clamp(8, PROSE_WIDTH);
    // "4. issues…" continues under "issues".
    let number = text
        .split_once(". ")
        .filter(|(n, _)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        .map_or(0, |(n, _)| n.len() + 2);
    let under = " ".repeat((indent + number).min(width / 2));
    let mut rows: Vec<String> = Vec::new();
    let mut row = " ".repeat(indent.min(width / 2));
    let mut empty = true;
    for word in text.split_whitespace() {
        if !empty && row.chars().count() + 1 + word.chars().count() > width {
            rows.push(std::mem::replace(&mut row, under.clone()));
            empty = true;
        }
        if !empty {
            row.push(' ');
        }
        row.push_str(word);
        empty = false;
    }
    rows.push(row);
    // A word longer than the row (an address) is cut.
    rows.iter().flat_map(|r| hard_wrap(r, width)).collect()
}

/// A key row on as many lines as it needs, broken between its parts.
fn wrap_keys(hint: &str, width: usize) -> Vec<String> {
    let mut rows: Vec<String> = Vec::new();
    for part in hint.split(pnxr_frontend::hints::SEP) {
        match rows.last_mut() {
            Some(row) if row.chars().count() + 4 + part.chars().count() <= width => {
                row.push_str(pnxr_frontend::hints::SEP);
                row.push_str(part);
            }
            _ => rows.push(part.to_owned()),
        }
    }
    rows
}

/// A text to read from its start (a message, a yes or no question): the
/// keys scroll it, and the key row stays and then names them. The logo
/// (About) is drawn when it fits above the whole text.
fn draw_text(
    frame: &mut Frame,
    title: &str,
    text: &[String],
    logo: bool,
    prewrapped: bool,
    hint: &str,
    scroll: &mut usize,
) {
    let screen = frame.area();
    let inner_width = box_width(screen).saturating_sub(4) as usize;
    // A help page is already laid out for this width.
    let mut body: Vec<Line> = if prewrapped {
        text.iter().map(|l| Line::raw(l.as_str())).collect()
    } else {
        text.iter().flat_map(|l| wrap_message(l, inner_width)).map(Line::raw).collect()
    };
    let room_for =
        |hint: &[String]| (screen.height.saturating_sub(4) as usize).saturating_sub(hint.len() + 1);
    let mut keys = wrap_keys(hint, inner_width);
    if body.len() > room_for(&keys) {
        keys = wrap_keys(&pnxr_frontend::hints::with_scroll(hint), inner_width);
    }
    let room = room_for(&keys);
    // The largest logo that fits above the whole text.
    let logo_rows = if logo {
        about::LOGO_SIZES.iter().copied().find(|rows| body.len() + usize::from(*rows) <= room)
    } else {
        None
    };
    if let Some(rows) = logo_rows {
        // The logo takes the first rows of the box.
        let blank = (0..rows).map(|_| Line::raw(""));
        body.splice(0..0, blank);
    }
    let mut lines = scrolled_rows(body, room, scroll);
    lines.push(Line::raw(""));
    lines.extend(keys.into_iter().map(|row| Line::styled(row, dim())));
    let area = draw_box(frame, title, lines);
    if let Some(rows) = logo_rows {
        let top = Rect::new(area.x + 1, area.y + 1, area.width.saturating_sub(2), rows);
        draw_logo(frame, rows, top);
    }
}

/// Draws the text logo of `rows` rows centred in `area`: half blocks for
/// the shape, nothing (the terminal's background) around it.
fn draw_logo(frame: &mut Frame, rows: u16, area: Rect) {
    let cells = about::logo_cells(rows);
    let width = cells.first().map_or(0, |row| row.len() as u16).min(area.width);
    let left = area.x + (area.width - width) / 2;
    let buffer = frame.buffer_mut();
    let rgb = |c: [u8; 3]| Color::Rgb(c[0], c[1], c[2]);
    for (y, row) in cells.iter().enumerate().take(usize::from(area.height)) {
        for (x, cell) in row.iter().enumerate().take(usize::from(width)) {
            let target = &mut buffer[(left + x as u16, area.y + y as u16)];
            match (cell.upper, cell.lower) {
                (None, None) => {
                    target.set_char(' ');
                }
                (Some(up), None) => {
                    target.set_char('▀').set_fg(rgb(up)).set_bg(Color::Reset);
                }
                (None, Some(down)) => {
                    target.set_char('▄').set_fg(rgb(down)).set_bg(Color::Reset);
                }
                (Some(up), Some(down)) => {
                    target.set_char('▀').set_fg(rgb(up)).set_bg(rgb(down));
                }
            }
        }
    }
}

/// A window with `lines` (wrapped to its width) and a key line under them.
/// With too many lines for the screen, the last ones are shown (what a
/// running log has just said). Returns the area.
fn draw_box(frame: &mut Frame, title: &str, lines: Vec<Line>) -> Rect {
    draw_box_fixed(frame, title, lines, None)
}

/// [`draw_box`] with the height of the content always `rows` (blank rows
/// below it), so the window does not change size while its content does.
fn draw_box_fixed(frame: &mut Frame, title: &str, lines: Vec<Line>, rows: Option<usize>) -> Rect {
    let screen = frame.area();
    let width = box_width(screen);
    let inner_width = width.saturating_sub(4) as usize;
    let mut wrapped: Vec<Line> = Vec::new();
    for line in lines {
        let style = line.spans.first().map(|s| s.style).unwrap_or_default();
        let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        for part in hard_wrap(&text, inner_width) {
            wrapped.push(Line::styled(part, style));
        }
    }
    let room = screen.height.saturating_sub(4) as usize;
    let height = rows.unwrap_or(wrapped.len()).min(room);
    if wrapped.len() > height {
        // The last rows matter (the verdict, the key line).
        let cut = wrapped.len() - height + 1;
        wrapped.drain(..cut);
        wrapped.insert(0, Line::styled(format!("… ({cut} earlier lines)"), dim()));
    }
    while wrapped.len() < height {
        wrapped.push(Line::raw(""));
    }
    let area = centered(screen, width, height as u16 + 2);
    frame.render_widget(Clear, area);
    let block = Block::bordered().title(Line::styled(format!(" {title} "), bold()));
    frame.render_widget(Paragraph::new(wrapped).block(block), area);
    area
}

/// The first two shortcuts of `a / b / c`: the help shows the main ones,
/// the F9 list has all of them.
fn first_keys(keys: &str) -> String {
    keys.split(" / ").take(2).collect::<Vec<_>>().join(" / ")
}

fn draw_help(frame: &mut Frame, app: &App) {
    let groups = app.context().keymap.help();
    let screen = frame.area();
    // As wide as the screen allows (up to 100), so labels are seldom cut.
    let width = screen.width.clamp(20, 100);
    let column_width = (width as usize).saturating_sub(4) / 2;
    let column = |groups: &[(Category, Vec<(String, &'static str)>)]| -> Vec<Line<'static>> {
        // The keys column is as wide as its longest keys, within a share
        // of the column, so a short column does not waste room.
        let longest = groups
            .iter()
            .flat_map(|(_, rows)| rows)
            .map(|(k, _)| first_keys(k).chars().count())
            .max();
        let key_width = longest.unwrap_or(0).min(column_width / 2).max(4);
        let label_width = column_width.saturating_sub(key_width + 5);
        let mut lines = Vec::new();
        for (category, rows) in groups {
            if !lines.is_empty() {
                lines.push(Line::raw(""));
            }
            lines.push(Line::styled(category.title().to_owned(), bold().fg(Color::Cyan)));
            for (keys, label) in rows {
                let label = fit(label, label_width);
                lines.push(Line::raw(format!(
                    "  {} {}",
                    fit(&first_keys(keys), key_width),
                    label.trim_end()
                )));
            }
        }
        lines
    };
    // Split the groups into two columns of similar height.
    let total: usize = groups.iter().map(|(_, rows)| rows.len() + 2).sum();
    let mut split = 0;
    let mut running = 0;
    for (i, (_, rows)) in groups.iter().enumerate() {
        if running >= total / 2 {
            break;
        }
        running += rows.len() + 2;
        split = i + 1;
    }
    let (first, second) = groups.split_at(split);
    let mut left = column(first);
    let mut right = column(second);
    // On a short screen the lists end in "…" instead of running over the
    // border; every command stays reachable in the F9 list.
    let room = screen.height.saturating_sub(4) as usize;
    for lines in [&mut left, &mut right] {
        if lines.len() > room && room > 0 {
            lines.truncate(room - 1);
            lines.push(Line::styled("  …", dim()));
        }
    }
    let height = left.len().max(right.len()) as u16 + 4;
    let area = centered(screen, width, height);
    frame.render_widget(Clear, area);
    let hint = shrink_hint(pnxr_frontend::hints::HELP, area.width.saturating_sub(4) as usize);
    let block = Block::bordered()
        .title(Line::styled(" Main shortcuts ", bold()))
        .title_bottom(Line::styled(format!(" {hint} "), dim()));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let [a, b] = Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)])
        .areas(inner.inner(ratatui::layout::Margin { horizontal: 1, vertical: 1 }));
    frame.render_widget(Paragraph::new(left), a);
    frame.render_widget(Paragraph::new(right), b);
}

/// Rows of the command list window, borders included (it never resizes).
const COMMANDS_HEIGHT: u16 = 24;

/// The command list: category buttons, what was typed, then the commands
/// as `Category/Command` with their shortcuts on the right.
/// Columns of the function-key column of the command list (`Shift+F5 Unpack`).
const FKEY_COLUMN: usize = 18;

fn draw_commands(frame: &mut Frame, app: &App, palette: &CommandPalette) -> Vec<Hit> {
    let mut hits = Vec::new();
    let view = commands_view(app, palette);
    let area = frame.area();
    let width = 96.min(area.width.saturating_sub(4)).max(20);
    // A fixed height: the window must not grow and shrink as the
    // typed filter narrows the list.
    let height = COMMANDS_HEIGHT.min(area.height.saturating_sub(2)).max(8);
    let rect = Rect { y: area.y + 1, ..centered(area, width, height) };
    frame.render_widget(Clear, rect);
    let block =
        Block::bordered().title(Line::styled(" Commands ", bold())).title_bottom(Line::styled(
            format!(" {} ", shrink_hint(&view.hint, rect.width.saturating_sub(6) as usize)),
            dim(),
        ));
    let inner = block.inner(rect);
    frame.render_widget(block, rect);

    let mut buttons = Vec::new();
    let mut button_x = inner.x;
    for (i, name) in view.categories.iter().enumerate() {
        let text = format!(" {name} ");
        let button_width = text.chars().count() as u16;
        hits.push(Hit::new(
            button_x,
            inner.y,
            button_width,
            1,
            Target::Pick { what: "category", index: i },
        ));
        button_x += button_width + 1;
        buttons.push(if i == view.category {
            Span::styled(text, highlight())
        } else {
            Span::raw(text)
        });
        buttons.push(Span::raw(" "));
    }
    let typed = match &view.recording {
        Some(name) => Line::styled(format!("Press the new shortcut for {name}"), bold()),
        None => Line::from(vec![Span::styled("> ", dim()), Span::raw(format!("{}_", view.filter))]),
    };
    let width = inner.width as usize;
    let visible = inner.height.saturating_sub(3) as usize;
    let mut lines = vec![Line::from(buttons), typed, Line::raw("")];
    // F1: what the highlighted command does, in up to three lines.
    let help = wrap_text(&view.help, width.saturating_sub(2), 3);
    let visible = visible.saturating_sub(if help.is_empty() { 0 } else { help.len() + 1 });
    let skip = (view.item + 1).saturating_sub(visible);
    if view.rows.is_empty() {
        lines.push(Line::styled(" Nothing matches", dim()));
    }
    for (i, row) in view.rows.iter().enumerate().skip(skip).take(visible) {
        hits.push(Hit::new(
            inner.x,
            inner.y + lines.len() as u16,
            inner.width,
            1,
            Target::Pick { what: "command", index: i },
        ));
        let keys_width = row.keys.chars().count() + FKEY_COLUMN + 1;
        let name = fit(&row.name, width.saturating_sub(keys_width + 5));
        let gap = width.saturating_sub(name.chars().count() + keys_width + 4);
        let mark = if row.mark.is_empty() { " " } else { row.mark.as_str() };
        let selected = i == view.item;
        let text_style = if selected { highlight() } else { Style::new() };
        let keys_style = if selected { highlight() } else { Style::new().fg(Color::Cyan) };
        lines.push(Line::from(vec![
            Span::styled(format!(" {mark} {name}{}", " ".repeat(gap)), text_style),
            Span::styled(format!("{:<FKEY_COLUMN$} ", fit(&row.fkey, FKEY_COLUMN)), keys_style),
            Span::styled(format!("{} ", row.keys), keys_style),
        ]));
    }
    if !help.is_empty() {
        lines.push(Line::raw(""));
        lines.extend(
            help.into_iter().map(|l| Line::styled(format!(" {l}"), Style::new().fg(Color::Yellow))),
        );
    }
    frame.render_widget(Paragraph::new(lines), inner);
    hits
}

/// `text` broken into lines of at most `width` characters at spaces, at
/// most `rows` of them (the last one ends in `…` when the text goes on).
fn wrap_text(text: &str, width: usize, rows: usize) -> Vec<String> {
    let width = width.max(8);
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if line.chars().count() + 1 + word.chars().count() <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    if lines.len() > rows {
        lines.truncate(rows);
        if let Some(last) = lines.last_mut() {
            *last = fit(&format!("{last} …"), width);
        }
    }
    lines
}

/// The visible part of a text field and the cursor column within it.
pub fn field_window(field: &TextField, width: usize) -> (String, usize) {
    let chars: Vec<char> = field.text().chars().collect();
    let width = width.max(1);
    let start = (field.cursor() + 1).saturating_sub(width);
    let visible: String = chars.iter().skip(start).take(width).collect();
    (visible, field.cursor() - start)
}

/// `text` cut into lines of at most `width` characters, at spaces.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(8);
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if line.chars().count() + 1 + word.chars().count() <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn draw_input(frame: &mut Frame, dialog: &InputDialog, hint: &str, scroll: &mut usize) -> Vec<Hit> {
    let screen = frame.area();
    let width = box_width(screen);
    let inner_width = width.saturating_sub(2) as usize;
    // The prompt may need several lines. The lines under the field have a
    // reserved room, so the window keeps its size while they change.
    let prompt: Vec<String> =
        wrap(&dialog.prompt, inner_width).iter().flat_map(|l| hard_wrap(l, inner_width)).collect();
    let reserved = dialog.purpose.preview_rows();
    let preview: Vec<String> =
        dialog.preview.iter().flat_map(|l| hard_wrap(l, inner_width)).collect();
    let (plain, scrolling) = (hint, pnxr_frontend::hints::with_scroll(hint));
    let hint = wrap_keys(plain, inner_width);
    // A path longer than the field is shown whole below it.
    let field_width = inner_width.saturating_sub(2);
    let overflow = dialog.shown().text().chars().count() > field_width;
    let full: Vec<String> = if overflow {
        hard_wrap(dialog.shown().text(), inner_width.saturating_sub(2))
    } else {
        Vec::new()
    };
    let full_rows = if dialog.purpose.is_path() { full.len().max(1) } else { 0 };
    let preview_rows = reserved + 1;
    let height = (4 + hint.len() + prompt.len() + full_rows + preview_rows) as u16;
    let height = height.min(screen.height.saturating_sub(2));
    let area = centered(screen, width, height);
    frame.render_widget(Clear, area);
    let block = Block::bordered().title(Line::styled(format!(" {} ", dialog.title), bold()));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let (visible, column) = field_window(&dialog.shown(), field_width);
    let mut lines: Vec<Line> = prompt.iter().map(|l| Line::raw(l.clone())).collect();
    let start = dialog.shown().cursor() - column;
    let _ = visible;
    let shown_chars: Vec<char> = dialog.shown().text().chars().collect();
    let mut field_line = vec![Span::styled(" ", Style::new().bg(Color::DarkGray))];
    field_line.extend(field_spans(
        &shown_chars,
        start,
        field_width,
        dialog.shown().selection(),
        Style::new().bg(Color::DarkGray),
    ));
    field_line.push(Span::styled(" ", Style::new().bg(Color::DarkGray)));
    lines.push(Line::from(field_line));
    if full_rows > 0 {
        for i in 0..full_rows {
            let row = full.get(i).cloned().unwrap_or_default();
            lines.push(Line::styled(format!(" {row}"), dim()));
        }
    }
    lines.push(Line::raw(""));
    // A short screen gives the lines under the field what is left; the
    // keys scroll through the ones that do not fit.
    let room_for = |hint: &[String]| {
        let used = lines.len() + 1 + hint.len();
        reserved.min(usize::from(inner.height).saturating_sub(used))
    };
    let hint =
        if preview.len() > room_for(&hint) { wrap_keys(&scrolling, inner_width) } else { hint };
    let room = room_for(&hint);
    let mut shown = scrolled_rows(preview.into_iter().map(Line::raw).collect(), room, scroll);
    shown.resize(room, Line::raw(""));
    lines.extend(shown);
    lines.push(Line::raw(""));
    lines.extend(hint.into_iter().map(|row| Line::styled(row, dim())));
    frame.render_widget(Paragraph::new(lines), inner);
    frame.set_cursor_position(Position {
        x: inner.x + 1 + column as u16,
        y: inner.y + prompt.len() as u16,
    });
    vec![Hit::new(
        inner.x + 1,
        inner.y + prompt.len() as u16,
        field_width as u16,
        1,
        Target::Input { skip: dialog.field.cursor() - column },
    )]
}

/// A form: its rows of controls, side by side when they fit (one under the
/// other when they do not), the error under the control it belongs to, the
/// keys below.
fn draw_form(frame: &mut Frame, view: &FormView) -> Vec<Hit> {
    // Places to click, as (x, line, width, rows, target) inside the window.
    let mut spots: Vec<(usize, usize, usize, usize, Target)> = Vec::new();
    let screen = frame.area();
    let width = box_width(screen);
    let inner_width = width.saturating_sub(2) as usize;
    let mut lines: Vec<Line> = Vec::new();
    let mut cursor: Option<(usize, usize)> = None;
    if !view.tabs.is_empty() {
        let mut spans = Vec::new();
        let mut at = 0;
        for (i, tab) in view.tabs.iter().enumerate() {
            let text = format!(" {tab} ");
            let tab_width = text.chars().count();
            spots.push((at, 0, tab_width, 1, Target::Tab(i)));
            at += tab_width + 1;
            spans.push(if i == view.tab && !view.tab_dim {
                Span::styled(text, highlight())
            } else if i == view.tab {
                Span::styled(
                    text,
                    Style::default().add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
                )
            } else {
                Span::raw(text)
            });
            spans.push(Span::raw(" "));
        }
        lines.push(Line::from(spans));
    }
    for row in &view.rows {
        let natural: usize = row.iter().map(|c| control_width(c) + 2).sum();
        let groups: Vec<&[ControlView]> =
            if natural <= inner_width { vec![row.as_slice()] } else { row.chunks(1).collect() };
        for group in groups {
            if let [control] = group
                && control.kind == "code"
                && let Some(code) = &control.code
            {
                let at = lines.len();
                lines.extend(text_view_lines(&code.view));
                if let Some([row, col]) = code.view.caret {
                    cursor = Some((1 + code.view.gutter + col, at + row));
                }
                lines.extend(completion_lines(&code.view));
                let (text, style) = if !code.view.prompt.is_empty() {
                    (code.view.prompt.clone(), bold())
                } else if code.view.notice_error {
                    (code.view.notice.clone(), Style::new().fg(Color::Red))
                } else {
                    (format!("{}   {}", code.view.status, code.view.notice), dim())
                };
                lines.push(Line::styled(format!(" {text}"), style));
                continue;
            }
            if let [control] = group
                && control.kind == "multi"
            {
                draw_multi(
                    control,
                    inner_width,
                    screen.height,
                    &mut lines,
                    &mut cursor,
                    &mut spots,
                );
                if !control.error.is_empty() {
                    lines.push(Line::styled(
                        format!("   ! {}", control.error),
                        Style::new().fg(Color::Red),
                    ));
                }
                continue;
            }
            let fixed: usize =
                group.iter().filter(|c| !stretches(c)).map(|c| control_width(c) + 2).sum();
            let stretchy = group.iter().filter(|c| stretches(c)).count().max(1);
            let room = inner_width.saturating_sub(fixed + 1 + 2 * stretchy) / stretchy;
            let mut spans: Vec<Span> = vec![Span::raw(" ")];
            let mut column = 1usize;
            let mut extra: Vec<Line> = Vec::new();
            for control in group {
                let (parts, at, skip) = draw_control(control, room);
                if let Some(at) = at {
                    cursor = Some((column + at, lines.len()));
                }
                let used: usize = parts.iter().map(|s| s.content.chars().count()).sum();
                let label_width =
                    if control.label.is_empty() { 0 } else { control.label.chars().count() + 1 };
                let id = control.id.clone();
                match control.kind.as_str() {
                    "check" => spots.push((column, lines.len(), used, 1, Target::Check(id))),
                    "option" => spots.push((
                        column + label_width,
                        lines.len(),
                        used.saturating_sub(label_width),
                        1,
                        Target::Option(id),
                    )),
                    "text" | "password" => spots.push((
                        column + label_width,
                        lines.len(),
                        used.saturating_sub(label_width),
                        1,
                        Target::Text { id, skip, top: 0 },
                    )),
                    _ => {}
                }
                spans.extend(parts);
                spans.push(Span::raw("  "));
                column += used + 2;
                if !control.error.is_empty() {
                    extra.push(Line::styled(
                        format!("   ! {}", control.error),
                        Style::new().fg(Color::Red),
                    ));
                }
                if control.kind == "list" {
                    // The rows come after the line of the controls and the
                    // lines of `extra` so far.
                    let at = lines.len() + 1 + extra.len() + usize::from(control.more_above > 0);
                    spots.push((
                        0,
                        at,
                        inner_width,
                        control.lines.len(),
                        Target::FormRows { id: control.id.clone(), first: control.more_above },
                    ));
                    if control.more_above > 0 {
                        extra.push(Line::styled(
                            format!("   … {} above", control.more_above),
                            dim(),
                        ));
                    }
                    for line in &control.lines {
                        let style = match (line.tone, line.selected) {
                            (_, true) => highlight(),
                            (pnxr_frontend::form::Tone::Dim, _) => dim(),
                            (pnxr_frontend::form::Tone::Bad, _) => Style::new().fg(Color::Red),
                            _ => Style::new(),
                        };
                        extra.push(Line::styled(
                            format!(" {}", fit(&line.text, inner_width.saturating_sub(2))),
                            style,
                        ));
                    }
                    if control.more_below > 0 {
                        extra.push(Line::styled(
                            format!("   … {} below", control.more_below),
                            dim(),
                        ));
                    }
                }
            }
            lines.push(Line::from(spans));
            lines.extend(extra);
        }
    }
    // Every tab has the room of the tallest, so the window keeps its size.
    if view.tab_lines > 0 {
        let wanted = view.tab_lines + 1;
        while lines.len() < wanted {
            lines.push(Line::raw(""));
        }
    }
    lines.push(Line::raw(""));
    let hint = wrap_keys(&view.hint, inner_width);
    let height =
        (lines.len() + hint.len() + 2).min(screen.height.saturating_sub(2) as usize) as u16;
    let area = centered(screen, width, height);
    frame.render_widget(Clear, area);
    let block = Block::bordered().title(Line::styled(format!(" {} ", view.title), bold()));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    lines.extend(hint.into_iter().map(|row| Line::styled(format!(" {row}"), dim())));
    frame.render_widget(Paragraph::new(lines), inner);
    if let Some((x, y)) = cursor {
        frame.set_cursor_position(Position { x: inner.x + x as u16, y: inner.y + y as u16 });
    }
    spots
        .into_iter()
        .filter(|(_, line, ..)| *line < usize::from(inner.height))
        .map(|(x, line, width, rows, target)| {
            Hit::new(
                inner.x + x as u16,
                inner.y + line as u16,
                width.min(usize::from(inner.width).saturating_sub(x)) as u16,
                rows as u16,
                target,
            )
        })
        .collect()
}

/// A multi-line field as a block of rows (a script): as many as the screen
/// leaves, scrolled to keep the cursor row in sight.
fn draw_multi(
    control: &ControlView,
    inner_width: usize,
    screen_height: u16,
    lines: &mut Vec<Line<'static>>,
    cursor: &mut Option<(usize, usize)>,
    spots: &mut Vec<(usize, usize, usize, usize, Target)>,
) {
    let height = if control.wrap {
        // Two rows, growing with the text up to the room there is.
        let room = usize::from(screen_height).saturating_sub(14).clamp(2, 6);
        control.text.chars().count().div_ceil(inner_width.saturating_sub(2).max(8)).clamp(2, room)
    } else {
        usize::from(screen_height).saturating_sub(12).clamp(4, 14)
    };
    let width = inner_width.saturating_sub(2).max(8);
    let before: Vec<char> = control.text.chars().take(control.cursor).collect();
    let row = before.iter().filter(|c| **c == '\n').count();
    let column = before.iter().rev().take_while(|c| **c != '\n').count();
    // The rows as they are drawn: (row of the text, first column, text).
    // A wrapping text is cut at the width; any other one scrolls sideways.
    let mut drawn: Vec<(usize, usize, String)> = Vec::new();
    let (mut at_row, mut at_column) = (0, 0);
    for (n, text) in control.text.split('\n').enumerate() {
        let chars: Vec<char> = text.chars().collect();
        if control.wrap {
            let mut start = 0;
            loop {
                let end = (start + width).min(chars.len());
                // The cursor at the very end of a full row goes on the next one.
                let last = end == chars.len();
                if n == row && column >= start && (column < end || (last && column <= end)) {
                    (at_row, at_column) = (drawn.len(), column - start);
                }
                drawn.push((n, start, chars[start..end].iter().collect()));
                if last {
                    if n == row && column == end && end - start == width {
                        drawn.push((n, end, String::new()));
                        (at_row, at_column) = (drawn.len() - 1, 0);
                    }
                    break;
                }
                start = end;
            }
        } else {
            let skip = if n == row { column.saturating_sub(width - 1) } else { 0 };
            if n == row {
                (at_row, at_column) = (drawn.len(), column - skip);
            }
            drawn.push((n, skip, chars.iter().skip(skip).take(width).collect()));
        }
    }
    if !control.label.is_empty() {
        lines.push(Line::raw(format!(" {}", control.label)));
    }
    let top = at_row.saturating_sub(height - 1);
    for n in 0..height {
        let (logical, skip, shown) =
            drawn.get(top + n).cloned().unwrap_or((drawn.len(), 0, String::new()));
        spots.push((
            1,
            lines.len(),
            width,
            1,
            Target::Text { id: control.id.clone(), skip, top: logical },
        ));
        // The characters before this row, to place the selection on it.
        let chars: Vec<char> = shown.chars().collect();
        let begins: usize =
            control.text.split('\n').take(logical).map(|r| r.chars().count() + 1).sum::<usize>()
                + skip;
        let sel = control.selection;
        let sel =
            (sel.1 > sel.0).then(|| (sel.0.saturating_sub(begins), sel.1.saturating_sub(begins)));
        let sel = sel.filter(|_| {
            control.selection.1 > begins && control.selection.0 <= begins + chars.len()
        });
        let mut spans = vec![Span::raw(" ")];
        if n == 0 && control.text.is_empty() && !control.placeholder.is_empty() {
            let mut example: Vec<char> = control.placeholder.chars().take(width).collect();
            example.resize(width, ' ');
            spans.push(Span::styled(
                example.into_iter().collect::<String>(),
                dim().bg(Color::DarkGray),
            ));
        } else {
            spans.extend(field_spans(&chars, 0, width, sel, Style::new().bg(Color::DarkGray)));
        }
        lines.push(Line::from(spans));
    }
    if control.focused {
        *cursor = Some((1 + at_column.min(width - 1), lines.len() - height + (at_row - top)));
    }
}

/// Whether a control takes the room that is left in its row.
fn stretches(control: &ControlView) -> bool {
    control.width == 0
        && matches!(control.kind.as_str(), "text" | "password" | "multi" | "readonly")
}

/// The columns a control needs in a row (a field needs 20 at least).
fn control_width(control: &ControlView) -> usize {
    let label = control.label.chars().count();
    match control.kind.as_str() {
        "check" => 4 + label,
        "option" => {
            let widest = control.options.iter().map(|o| o.chars().count()).max().unwrap_or(0);
            label + 1 + widest + 4
        }
        "readonly" => control.text.chars().count().max(1),
        "list" => 0,
        _ if control.width > 0 => label + 1 + control.width,
        _ => label + 1 + 20,
    }
}

/// A control as spans, in `room` columns when it stretches, and where the
/// cursor goes in it (columns from its start) when it has the focus.
fn draw_control(control: &ControlView, room: usize) -> (Vec<Span<'static>>, Option<usize>, usize) {
    let label =
        if control.label.is_empty() { String::new() } else { format!("{} ", control.label) };
    let focus = if control.focused { highlight() } else { Style::new() };
    match control.kind.as_str() {
        "check" => {
            let mark = if control.checked { "[x]" } else { "[ ]" };
            (vec![Span::styled(format!("{mark} {}", control.label), focus)], None, 0)
        }
        "option" => {
            (vec![Span::raw(label), Span::styled(format!("< {} >", control.text), focus)], None, 0)
        }
        "readonly" if control.marked => (
            vec![Span::styled(control.text.clone(), Style::new().add_modifier(Modifier::BOLD))],
            None,
            0,
        ),
        "readonly" => (vec![Span::styled(control.text.clone(), dim())], None, 0),
        "list" => (Vec::new(), None, 0),
        _ => {
            let field_width = if control.width > 0 {
                control.width
            } else {
                room.saturating_sub(label.chars().count()).max(8)
            };
            let chars: Vec<char> = control.text.chars().collect();
            let first = control.cursor.saturating_sub(field_width.saturating_sub(1));
            let at = label.chars().count() + control.cursor.saturating_sub(first);
            // Red while what is typed is not valid yet, blue once it is.
            let style = match control.validity {
                Some(false) => Style::new().bg(Color::DarkGray).fg(Color::LightRed),
                Some(true) => Style::new().bg(Color::DarkGray).fg(Color::LightBlue),
                None => Style::new().bg(Color::DarkGray),
            };
            let mut spans = vec![Span::raw(label)];
            spans.extend(field_spans(&chars, first, field_width, Some(control.selection), style));
            (spans, control.focused.then_some(at), first)
        }
    }
}

/// Cuts `text` into rows of at most `width` columns at spaces. The first
/// `hang` columns stay as they are on the first row (a padded column), and the
/// rows after it start under the end of them. A word longer than a row is cut.
fn wrap_row(text: &str, width: usize, hang: usize) -> Vec<String> {
    let width = width.max(hang + 8);
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= width {
        return vec![text.to_owned()];
    }
    let hang = hang.min(chars.len());
    let prefix: String = chars[..hang].iter().collect();
    let body: String = chars[hang..].iter().collect();
    let indent = " ".repeat(hang);
    let mut rows: Vec<String> = Vec::new();
    let mut row = prefix;
    let mut fresh = true;
    for word in body.split(' ').filter(|w| !w.is_empty()) {
        let mut word: Vec<char> = word.chars().collect();
        let need = row.chars().count() + usize::from(!fresh) + word.len();
        if !fresh && need > width {
            rows.push(std::mem::replace(&mut row, indent.clone()));
            fresh = true;
        }
        while row.chars().count() + usize::from(!fresh) + word.len() > width {
            let room = width.saturating_sub(row.chars().count() + usize::from(!fresh)).max(1);
            if !fresh {
                row.push(' ');
            }
            row.extend(word.drain(..room.min(word.len())));
            rows.push(std::mem::replace(&mut row, indent.clone()));
            fresh = true;
        }
        if !word.is_empty() {
            if !fresh {
                row.push(' ');
            }
            row.extend(word);
            fresh = false;
        }
    }
    if !fresh || rows.is_empty() {
        rows.push(row);
    }
    rows
}

/// Draws a list dialog; returns its page height.
fn draw_choose(frame: &mut Frame, dialog: &ChooseDialog, footer: &str) -> (usize, Vec<Hit>) {
    let area = frame.area();
    let longest = dialog.items.iter().map(|i| i.chars().count()).max().unwrap_or(20);
    let filtering = dialog.keeps_size();
    // The plugin list wraps long descriptions onto the next row instead of
    // cutting them.
    let wraps = matches!(dialog.purpose, ChoosePurpose::MessageLog(_));
    // A list that is filtered while typing keeps one size whatever is left
    // in it; others fit their rows, but never less than half the screen.
    let width = if filtering {
        box_width(area) as usize
    } else if wraps {
        (area.width as usize * 8 / 10).max(60)
    } else {
        (longest + 4)
            .max(dialog.title.chars().count() + 6)
            .max(footer.chars().count() + 4)
            .max(40)
            .max(area.width as usize / 2)
    }
    .min(area.width.saturating_sub(2) as usize) as u16;
    let room = area.height.saturating_sub(2);
    let inner_width = width.saturating_sub(2) as usize;
    // The visual rows: (item, text). One per item unless the list wraps.
    let visual: Vec<(usize, String)> = if wraps {
        dialog
            .items
            .iter()
            .enumerate()
            .flat_map(|(i, item)| {
                // A plugin row starts with its padded origin; a message does not.
                let hang = if item.starts_with("Official ") || item.starts_with("Unofficial ") {
                    11
                } else {
                    2
                };
                wrap_row(item, inner_width.saturating_sub(1), hang)
                    .into_iter()
                    .map(move |row| (i, row))
            })
            .collect()
    } else {
        dialog.items.iter().cloned().enumerate().collect()
    };
    let height = if filtering {
        (area.height * 7 / 10).max(8).min(room)
    } else {
        (visual.len() as u16 + 3).clamp(5, room)
    };
    let rect = centered(area, width, height);
    frame.render_widget(Clear, rect);
    let footer = shrink_hint(footer, rect.width.saturating_sub(4) as usize);
    let block = Block::bordered()
        .title(Line::styled(format!(" {} ", dialog.title), bold()))
        .title_bottom(Line::styled(format!(" {footer} "), dim()));
    let inner = block.inner(rect);
    frame.render_widget(block, rect);
    let rows = inner.height as usize;
    // Scrolling is by visual row: the cursor's item stays in view.
    let last_of_cursor = visual.iter().rposition(|(i, _)| *i == dialog.cursor).unwrap_or(0);
    let offset = (last_of_cursor + 1).saturating_sub(rows);
    let mut hits = Vec::new();
    if !dialog.items.is_empty() {
        for (n, (i, _)) in visual.iter().skip(offset).take(rows).enumerate() {
            hits.push(Hit::new(
                inner.x,
                inner.y + n as u16,
                inner.width,
                1,
                Target::List { what: "choose", first: *i, per: 1 },
            ));
        }
    }
    let lines: Vec<Line> = if dialog.items.is_empty() {
        vec![Line::styled("(nothing yet)", dim())]
    } else {
        visual
            .iter()
            .skip(offset)
            .take(rows)
            .map(|(i, item)| {
                let text = fit(item, inner.width as usize);
                if *i == dialog.cursor {
                    return Line::styled(text, highlight());
                }
                // The end of the row (a flag) has a colour of its own.
                match dialog.marks.get(*i).copied().flatten() {
                    Some(mark) if !wraps && mark.from < text.chars().count() => {
                        let head: String = text.chars().take(mark.from).collect();
                        let tail: String = text.chars().skip(mark.from).collect();
                        let color = match mark.accent {
                            // Mid tones: readable on a dark and on a light theme.
                            Accent::Info => Color::Rgb(0x3f, 0x82, 0xf0),
                            Accent::Warn => Color::Rgb(0xd1, 0x8a, 0x00),
                            Accent::Bad => Color::Red,
                        };
                        Line::from(vec![
                            Span::raw(head),
                            Span::styled(tail, Style::new().fg(color)),
                        ])
                    }
                    _ => Line::raw(text),
                }
            })
            .collect()
    };
    frame.render_widget(Paragraph::new(lines), inner);
    (rows, hits)
}

/// Draws the full-screen viewer; returns its page height.
fn draw_viewer(frame: &mut Frame, viewer: &Viewer, area: Rect) -> usize {
    frame.render_widget(Clear, area);
    let view = pnxr_frontend::view::viewer_view(viewer, area.height.saturating_sub(2) as usize);
    let mut title = format!(" {} [{}] ", view.title, view.mode);
    if !viewer.shows_image() {
        title.push_str(&format!("{}% ", view.percent));
    }
    if view.truncated {
        title.push_str("(first 16 MiB) ");
    }
    let mut block = Block::bordered()
        .title(Line::styled(title, bold()))
        .title_bottom(Line::styled(format!(" {} ", view.keys), dim()));
    if !view.info.is_empty() {
        block = block.title_bottom(Line::styled(format!(" {} ", view.info), dim()).right_aligned());
    }
    let inner = block.inner(area);
    frame.render_widget(block, area);
    draw_content(frame, viewer, inner, false);
    inner.height as usize
}

/// The words offered while typing, one row each, the chosen one reversed.
fn completion_lines(view: &pnxr_frontend::textwin::TextView) -> Vec<Line<'static>> {
    view.completion
        .iter()
        .map(|row| {
            let style = if row.selected { highlight() } else { Style::new() };
            Line::from(vec![
                Span::styled(format!(" {:<18}", row.label), style),
                Span::styled(format!(" {}", row.detail), if row.selected { style } else { dim() }),
            ])
        })
        .collect()
}

/// The visible rows of a text view: line numbers, colours, the selection.
fn text_view_lines(view: &pnxr_frontend::textwin::TextView) -> Vec<Line<'static>> {
    let mut lines: Vec<Line> = Vec::new();
    for (row, text) in view.lines.iter().enumerate() {
        let mut spans: Vec<Span> = Vec::new();
        if let Some(number) = view.numbers.get(row) {
            spans.push(Span::styled(number.clone(), dim()));
        }
        let selection = view.selections.get(row).copied().flatten();
        let pieces: Vec<(String, Style)> = match view.spans.get(row) {
            Some(line) if !line.is_empty() => {
                line.iter().map(|s| (s.text.clone(), rich_style(&s.style))).collect()
            }
            _ => vec![(text.clone(), Style::new())],
        };
        let mut x = 0usize;
        for (piece, style) in pieces {
            for c in piece.chars() {
                let w = pnxr_frontend::textwin::cells(c).max(1);
                let selected = selection.is_some_and(|[a, b]| x >= a && x < b);
                spans.push(Span::styled(
                    c.to_string(),
                    if selected { style.add_modifier(Modifier::REVERSED) } else { style },
                ));
                x += w;
            }
        }
        lines.push(Line::from(spans));
    }
    lines
}

/// Draws the text window (View, Edit, New text file) in `area`.
fn draw_text_window(frame: &mut Frame, view: &pnxr_frontend::textwin::TextView, area: Rect) {
    frame.render_widget(Clear, area);
    let mut title = format!(" {} ", view.title);
    title.push_str(&format!("{}% ", view.percent));
    let block = Block::bordered()
        .title(Line::styled(title, bold()))
        .title_bottom(Line::styled(format!(" {} ", view.keys), dim()))
        .title_bottom(Line::styled(format!(" {} ", view.status), dim()).right_aligned());
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let mut top = inner.y;
    if let Some(name) = &view.name {
        let style = if view.in_name { highlight() } else { Style::new() };
        let line = Line::from(vec![
            Span::styled("Name  ", dim()),
            Span::styled(format!("{name} "), style),
        ]);
        frame.render_widget(Paragraph::new(line), Rect::new(inner.x, inner.y, inner.width, 1));
        top += 1;
    }
    let height = inner.height.saturating_sub(top - inner.y + 1);
    let body = Rect::new(inner.x, top, inner.width, height);
    let lines = text_view_lines(view);
    frame.render_widget(Paragraph::new(lines), body);
    // The line at the bottom: the question, or the news.
    let last = Rect::new(inner.x, inner.y + inner.height.saturating_sub(1), inner.width, 1);
    let (text, style) = if !view.prompt.is_empty() {
        (view.prompt.clone(), bold())
    } else if view.notice_error {
        (view.notice.clone(), Style::new().fg(Color::Red))
    } else {
        (view.notice.clone(), dim())
    };
    frame.render_widget(Paragraph::new(Line::styled(text, style)), last);
    if view.prompt.is_empty() {
        if view.in_name {
            if let Some(name) = &view.name {
                let x = inner.x + 6 + name.chars().count() as u16;
                frame.set_cursor_position(Position::new(
                    x.min(inner.right().saturating_sub(1)),
                    inner.y,
                ));
            }
        } else if let Some([row, col]) = view.caret {
            let x = inner.x + view.gutter as u16 + col as u16;
            let y = top + row as u16;
            if y < top + height {
                frame.set_cursor_position(Position::new(x.min(inner.right().saturating_sub(1)), y));
            }
        }
    }
}

/// Draws what a viewer shows (text, hex, a document or a picture) in `area`.
fn draw_content(frame: &mut Frame, viewer: &Viewer, area: Rect, actual: bool) {
    let page = area.height as usize;
    if let Some(error) = &viewer.error {
        let line = Line::styled(error.clone(), Style::new().fg(Color::Red));
        frame.render_widget(Paragraph::new(line).wrap(Wrap { trim: false }), area);
        return;
    }
    if viewer.data.is_none() {
        frame.render_widget(Paragraph::new(Line::styled("loading…", dim())), area);
        return;
    }
    if viewer.shows_image() {
        match &viewer.image {
            Some(picture) => draw_image(frame, picture, viewer.zoom, area, actual),
            None => frame.render_widget(Paragraph::new(Line::styled("drawing…", dim())), area),
        }
        return;
    }
    if viewer.rich.is_some() && !viewer.hex {
        // A video: its first picture above the sheet when there is room.
        let mut area = area;
        if let Some(picture) = &viewer.frame
            && area.height >= 16
        {
            let height = (area.height / 2).min(12);
            let top = Rect { height, ..area };
            crate::graphics::draw_blocks(frame, picture, top, false);
            area = Rect { y: area.y + height, height: area.height - height, ..area };
        }
        let page = area.height as usize;
        let mut lines: Vec<Line> = viewer.visible_rich(page).iter().map(rich_line).collect();
        if let Some(note) = &viewer.frame_note
            && lines.len() < page
        {
            lines.push(Line::raw(""));
            lines.push(Line::styled(note.clone(), dim()));
        }
        frame.render_widget(Paragraph::new(lines), area);
        return;
    }
    let tinted = viewer.visible_tinted(page);
    if viewer.can_select() {
        draw_selectable_text(frame, viewer, &tinted, area);
        return;
    }
    let lines: Vec<Line> = if tinted.is_empty() {
        viewer.visible_rows(page).into_iter().map(Line::raw).collect()
    } else {
        tinted.iter().map(rich_line).collect()
    };
    let mut paragraph = Paragraph::new(lines);
    if viewer.wrap && !viewer.hex {
        paragraph = paragraph.wrap(Wrap { trim: false });
    }
    frame.render_widget(paragraph, area);
}

/// The characters of a line of text, each with its colour (the coloured
/// spans of a source file, or plain).
fn styled_chars(text: &str, tinted: Option<&pnxr_preview::rich::Line>) -> Vec<(char, Style)> {
    match tinted {
        Some(line) => line
            .iter()
            .flat_map(|span| {
                let style = rich_style(&span.style);
                span.text.chars().map(move |c| (c, style)).collect::<Vec<_>>()
            })
            .collect(),
        None => text.chars().map(|c| (c, Style::new())).collect(),
    }
}

/// Text or a source file with a selection: the rows from the scroll position,
/// wrapped the way the mouse finds them (`Viewer::locate`), the selected
/// characters reversed.
fn draw_selectable_text(
    frame: &mut Frame,
    viewer: &Viewer,
    tinted: &[pnxr_preview::rich::Line],
    area: Rect,
) {
    let selected = viewer.visible_selection(area.height as usize);
    let mut rows: Vec<Line> = Vec::new();
    for (at, text) in viewer.lines.iter().skip(viewer.scroll).enumerate() {
        if rows.len() >= area.height as usize {
            break;
        }
        let chars = styled_chars(text, tinted.get(at));
        let range = selected.get(at).copied().flatten();
        let pieces = if viewer.wrap {
            pnxr_frontend::viewer_select::wrap_pieces(text, area.width as usize)
        } else {
            vec![(0, chars.len())]
        };
        for (from, to) in pieces {
            let spans: Vec<Span> = chars
                .iter()
                .enumerate()
                .skip(from)
                .take(to.saturating_sub(from))
                .map(|(column, (c, style))| {
                    let on = range.is_some_and(|[a, b]| column >= a && column < b);
                    let style = if on { style.add_modifier(Modifier::REVERSED) } else { *style };
                    Span::styled(c.to_string(), style)
                })
                .collect();
            // A selected end of line (an empty line too) shows as one cell.
            let mut spans = spans;
            if let Some([_, b]) = range
                && b > chars.len()
                && to >= chars.len()
            {
                spans.push(Span::styled(" ", Style::new().add_modifier(Modifier::REVERSED)));
            }
            rows.push(Line::from(spans));
            if rows.len() >= area.height as usize {
                break;
            }
        }
    }
    frame.render_widget(Paragraph::new(rows), area);
}

/// A line of a formatted document in terminal colours.
fn rich_line(line: &pnxr_preview::rich::Line) -> Line<'static> {
    Line::from(
        line.iter()
            .map(|span| Span::styled(span.text.clone(), rich_style(&span.style)))
            .collect::<Vec<_>>(),
    )
}

/// How a document style looks in a terminal.
fn rich_style(style: &pnxr_preview::rich::Style) -> Style {
    use pnxr_preview::rich::Tone;
    let mut out = Style::new();
    match style.heading {
        0 => {}
        1 => out = out.fg(Color::Yellow).add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
        2 => out = out.fg(Color::Yellow).add_modifier(Modifier::BOLD),
        _ => out = out.fg(Color::Cyan).add_modifier(Modifier::BOLD),
    }
    if style.bold {
        out = out.add_modifier(Modifier::BOLD);
    }
    if style.italic {
        out = out.add_modifier(Modifier::ITALIC);
    }
    if style.code {
        out = out.fg(Color::Green);
    }
    if style.link {
        out = out.fg(Color::Blue).add_modifier(Modifier::UNDERLINED);
    }
    if style.mark {
        out = out.add_modifier(Modifier::DIM);
    }
    if style.removed {
        out = out.fg(Color::Red);
    }
    match style.tone {
        Tone::Plain => {}
        Tone::Keyword => out = out.fg(Color::Magenta),
        Tone::Str => out = out.fg(Color::Green),
        Tone::Number => out = out.fg(Color::Yellow),
        Tone::Comment => out = out.add_modifier(Modifier::DIM | Modifier::ITALIC),
        Tone::Name => out = out.fg(Color::Cyan),
    }
    out
}

/// Draws the zoomed part of a picture centered in `area` with half-block
/// characters.
fn draw_image(frame: &mut Frame, picture: &image::RgbaImage, zoom: Zoom, area: Rect, actual: bool) {
    let (x, y, w, h) = zoom.region(picture.width(), picture.height());
    let cropped;
    let shown = if (w, h) == picture.dimensions() {
        picture
    } else {
        cropped = image::imageops::crop_imm(picture, x, y, w, h).to_image();
        &cropped
    };
    if crate::graphics::draw_graphics(frame, shown, area, actual) {
        return;
    }
    let sextants = crate::graphics::mode() == crate::graphics::Mode::Sextants;
    crate::graphics::draw_blocks(frame, shown, area, sextants);
}

/// Draws the settings screen (Ctrl+,): options, shortcuts and commands.
fn draw_settings(
    frame: &mut Frame,
    app: &App,
    screen: &pnxr_frontend::settings::SettingsScreen,
) -> Vec<Hit> {
    let area = frame.area();
    let rect =
        centered(area, area.width.saturating_sub(4).min(100), area.height.saturating_sub(2).max(8));
    frame.render_widget(Clear, rect);
    let rows = rect.height.saturating_sub(3) as usize;
    let view = pnxr_frontend::view::settings_view(app, screen, rows);
    let hint_style = if view.recording { Style::new().fg(Color::Yellow) } else { dim() };
    let block = Block::bordered()
        .title(Line::styled(format!(" Settings {}% ", view.percent), bold()))
        .title_bottom(Line::styled(format!(" {} ", view.hint), hint_style));
    let inner = block.inner(rect);
    frame.render_widget(block, rect);
    // The short help of the highlighted option takes the last row.
    let (inner, help_row) = if inner.height > 1 {
        let list = Rect { height: inner.height - 1, ..inner };
        let help = Rect { y: inner.y + inner.height - 1, height: 1, ..inner };
        (list, Some(help))
    } else {
        (inner, None)
    };
    if let Some(help_row) = help_row {
        frame.render_widget(
            Paragraph::new(Line::styled(fit(&view.help, help_row.width as usize), dim())),
            help_row,
        );
    }
    // The first row shown is the cursor's place less its place in the view.
    let first = screen.cursor.saturating_sub(view.cursor);
    let hits = view
        .rows
        .iter()
        .enumerate()
        .filter(|(_, row)| row.kind != "header")
        .map(|(n, _)| {
            Hit::new(
                inner.x,
                inner.y + n as u16,
                inner.width,
                1,
                Target::List { what: "setting", first: first + n, per: 1 },
            )
        })
        .collect();
    let width = inner.width as usize;
    let value_width = (width / 3).clamp(12, 40);
    let label_width = width.saturating_sub(value_width + 3);
    let lines: Vec<Line> = view
        .rows
        .iter()
        .enumerate()
        .map(|(i, row)| {
            if row.kind == "header" {
                return Line::styled(
                    fit(&row.label, width),
                    Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD),
                );
            }
            let mark = if row.changed { "*" } else { " " };
            let text = format!(
                " {} {mark} {}",
                fit(&row.label, label_width),
                fit(&row.value, value_width)
            );
            let style = if i == view.cursor {
                highlight()
            } else if row.kind == "command" {
                Style::new().fg(Color::Cyan)
            } else {
                Style::new()
            };
            Line::styled(text, style)
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), inner);
    hits
}

fn draw_jobs(frame: &mut Frame, app: &App, cursor: usize) -> Vec<Hit> {
    let mut hits = Vec::new();
    let area = frame.area();
    let rect =
        centered(area, area.width.saturating_sub(6).max(40), area.height.saturating_sub(4).max(8));
    frame.render_widget(Clear, rect);
    let block = Block::bordered().title(Line::styled(" Transfer queue ", bold())).title_bottom(
        Line::styled(
            format!(
                " {} ",
                shrink_hint(
                    &pnxr_frontend::hints::jobs(app.jobs.iter().any(|job| job.state.is_final())),
                    rect.width.saturating_sub(6) as usize
                )
            ),
            dim(),
        ),
    );
    let inner = block.inner(rect);
    frame.render_widget(block, rect);
    let lines: Vec<Line> = if app.jobs.is_empty() {
        vec![Line::styled("No transfers", dim())]
    } else {
        let mut lines = Vec::new();
        // Three rows a job; the highlighted one stays in sight.
        let visible = (inner.height as usize / 3).max(1);
        let offset = (cursor + 1).saturating_sub(visible);
        let shown = app.jobs.len().saturating_sub(offset).min(visible + 1);
        hits.push(Hit::new(
            inner.x,
            inner.y,
            inner.width,
            (shown * 3).min(inner.height as usize) as u16,
            Target::List { what: "job", first: offset, per: 3 },
        ));
        for (i, job) in app.jobs.iter().enumerate().skip(offset) {
            let text = fit(&job_line(job, app), inner.width as usize);
            let width = inner.width as usize;
            let route = fit(&format!("      {}", job_route(job, app)), width);
            let how = fit(&format!("      {}", job_how(job, app)), width);
            let style = match job.state {
                JobState::Failed => Style::new().fg(Color::Red),
                JobState::Completed | JobState::Cancelled => dim(),
                _ => Style::new(),
            };
            let (first, rest) = if i == cursor {
                (style.add_modifier(Modifier::REVERSED), style.add_modifier(Modifier::REVERSED))
            } else {
                (style, dim())
            };
            lines.push(Line::styled(text, first));
            lines.push(Line::styled(route, rest));
            lines.push(Line::styled(how, rest));
        }
        lines
    };
    frame.render_widget(Paragraph::new(lines), inner);
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_pads_and_cuts() {
        assert_eq!(fit("abc", 5), "abc  ");
        assert_eq!(fit("abcdef", 4), "abc…");
        assert_eq!(fit("città", 5), "città");
        assert_eq!(fit("x", 0), "");
    }

    #[test]
    fn centered_rect_stays_inside() {
        let area = Rect::new(0, 0, 80, 24);
        assert_eq!(centered(area, 20, 10), Rect::new(30, 7, 20, 10));
        assert_eq!(centered(area, 200, 100), area);
    }

    #[test]
    fn field_window_follows_the_cursor() {
        let field = TextField::new("abcdefghij");
        assert_eq!(field_window(&field, 4), ("hij".to_owned(), 3));
        let mut field = TextField::new("abcdefghij");
        field.set_cursor(0);
        assert_eq!(field_window(&field, 4), ("abcd".to_owned(), 0));
    }
}
