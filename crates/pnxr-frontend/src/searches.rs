//! Search conditions typed as text, and searches kept by name.

use std::time::{Duration, SystemTime};

use pnxr_config::SavedSearch;
use pnxr_index::{ContentQuery, Mask, SearchCriteria};
use pnxr_panel::format::parse_size;

/// Parses the size and age conditions: words such as `>10M`, `<1G`,
/// `newer:7d`, `older:2w` (units `h`, `d`, `w`, `m` for 30 days, `y`), and
/// `archives` to search inside archive files too.
pub fn apply_filters(
    criteria: &mut SearchCriteria,
    text: &str,
    now: SystemTime,
) -> Result<(), String> {
    for word in text.split_whitespace() {
        if let Some(size) = word.strip_prefix('>') {
            criteria.min_size =
                Some(parse_size(size).ok_or_else(|| format!("Not a size: {size}"))?);
        } else if let Some(size) = word.strip_prefix('<') {
            criteria.max_size =
                Some(parse_size(size).ok_or_else(|| format!("Not a size: {size}"))?);
        } else if let Some(age) = word.strip_prefix("newer:") {
            criteria.modified_after = Some(now - parse_age(age)?);
        } else if let Some(age) = word.strip_prefix("older:") {
            criteria.modified_before = Some(now - parse_age(age)?);
        } else if word == "archives" {
            criteria.archives = true;
        } else {
            return Err(format!(
                "Not understood: {word} (use >10M, <1G, newer:7d, older:2w, archives)"
            ));
        }
    }
    Ok(())
}

pub(crate) fn parse_age(text: &str) -> Result<Duration, String> {
    let split = text.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(text.len());
    let (number, unit) = text.split_at(split);
    let number: u64 = number.parse().map_err(|_| format!("Not an age: {text}"))?;
    let hours = match unit {
        "h" => 1,
        "" | "d" => 24,
        "w" => 24 * 7,
        "m" => 24 * 30,
        "y" => 24 * 365,
        _ => return Err(format!("Not an age: {text} (use 12h, 7d, 2w, 3m, 1y)")),
    };
    Ok(Duration::from_secs(number * hours * 3600))
}

/// The conditions of a search: what the dialogs ask for.
pub fn criteria(
    mask: &str,
    content: &str,
    filters: &str,
    now: SystemTime,
) -> Result<SearchCriteria, String> {
    criteria_with_case(mask, content, filters, false, now)
}

/// Like [`criteria`], with a choice of upper and lower case in the text.
pub fn criteria_with_case(
    mask: &str,
    content: &str,
    filters: &str,
    case_sensitive: bool,
    now: SystemTime,
) -> Result<SearchCriteria, String> {
    let mut criteria = SearchCriteria {
        name: Mask::parse(mask).map_err(|e| e.to_string())?,
        content: (!content.is_empty())
            .then(|| ContentQuery::parse(content, case_sensitive))
            .transpose()
            .map_err(|e| format!("Not a regular expression: {e}"))?,
        ..SearchCriteria::default()
    };
    apply_filters(&mut criteria, filters, now)?;
    Ok(criteria)
}

/// The conditions of a saved search.
pub fn saved_criteria(search: &SavedSearch, now: SystemTime) -> Result<SearchCriteria, String> {
    criteria_with_case(&search.mask, &search.content, &search.filters, search.case_sensitive, now)
}

/// One line describing a saved search, for the list.
pub fn describe(search: &SavedSearch) -> String {
    let mut parts = vec![if search.mask.is_empty() { "*".to_owned() } else { search.mask.clone() }];
    if !search.content.is_empty() {
        parts.push(format!("containing \"{}\"", search.content));
    }
    if !search.filters.is_empty() {
        parts.push(search.filters.clone());
    }
    if search.case_sensitive {
        parts.push("case sensitive".to_owned());
    }
    format!("{}  ({})", search.name, parts.join(", "))
}

// ------------------------------------------------------------- the form

/// The fields of the search form, as the program reads them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchForm {
    /// File name mask.
    pub name: String,
    /// Text to find.
    pub content: String,
    /// Larger than (`10M`, or `>10M`).
    pub larger: String,
    /// Smaller than.
    pub smaller: String,
    /// Newer than (`7d`, or `newer:7d`).
    pub newer: String,
    /// Older than.
    pub older: String,
    /// The name is a regular expression.
    pub regex_name: bool,
    /// The text is a regular expression.
    pub regex_content: bool,
    /// Upper and lower case count in the text.
    pub case_sensitive: bool,
    /// Search inside archive files too.
    pub archives: bool,
}

/// What is wrong with the search form: the field and the explanation.
pub type FormError = (&'static str, String);

fn bare<'a>(value: &'a str, prefixes: &[&str]) -> &'a str {
    let value = value.trim();
    for prefix in prefixes {
        if let Some(rest) = value.strip_prefix(prefix) {
            return rest.trim();
        }
    }
    value
}

impl SearchForm {
    /// The form as a search that can be saved and run: the check boxes
    /// become the `re:` prefix and the words of the size and age conditions.
    pub fn to_search(&self) -> SavedSearch {
        let with_re = |text: &str, regex: bool| {
            let text = text.trim();
            if regex && !text.is_empty() && !text.starts_with("re:") {
                format!("re:{text}")
            } else {
                text.to_owned()
            }
        };
        let mut words = Vec::new();
        let larger = bare(&self.larger, &[">"]);
        if !larger.is_empty() {
            words.push(format!(">{larger}"));
        }
        let smaller = bare(&self.smaller, &["<"]);
        if !smaller.is_empty() {
            words.push(format!("<{smaller}"));
        }
        let newer = bare(&self.newer, &["newer:"]);
        if !newer.is_empty() {
            words.push(format!("newer:{newer}"));
        }
        let older = bare(&self.older, &["older:"]);
        if !older.is_empty() {
            words.push(format!("older:{older}"));
        }
        if self.archives {
            words.push("archives".to_owned());
        }
        let name = with_re(&self.name, self.regex_name);
        SavedSearch {
            name: String::new(),
            mask: if name.is_empty() { "*".to_owned() } else { name },
            content: with_re(&self.content, self.regex_content),
            filters: words.join(" "),
            case_sensitive: self.case_sensitive,
        }
    }

    /// The form that shows `search` (the reverse of [`to_search`](Self::to_search)).
    pub fn from_search(search: &SavedSearch) -> Self {
        let (name, regex_name) = match search.mask.strip_prefix("re:") {
            Some(rest) => (rest.to_owned(), true),
            None => (search.mask.clone(), false),
        };
        let (content, regex_content) = match search.content.strip_prefix("re:") {
            Some(rest) => (rest.to_owned(), true),
            None => (search.content.clone(), false),
        };
        let mut form = SearchForm {
            name,
            content,
            regex_name,
            regex_content,
            case_sensitive: search.case_sensitive,
            ..SearchForm::default()
        };
        for word in search.filters.split_whitespace() {
            if let Some(size) = word.strip_prefix('>') {
                form.larger = size.to_owned();
            } else if let Some(size) = word.strip_prefix('<') {
                form.smaller = size.to_owned();
            } else if let Some(age) = word.strip_prefix("newer:") {
                form.newer = age.to_owned();
            } else if let Some(age) = word.strip_prefix("older:") {
                form.older = age.to_owned();
            } else if word == "archives" {
                form.archives = true;
            }
        }
        form
    }

    /// The conditions the form asks for, or the field that is wrong.
    pub fn criteria(&self, now: SystemTime) -> Result<SearchCriteria, FormError> {
        let search = self.to_search();
        Mask::parse(&search.mask).map_err(|e| ("name", e.to_string()))?;
        if !search.content.is_empty() {
            ContentQuery::parse(&search.content, search.case_sensitive)
                .map_err(|e| ("content", format!("Not a regular expression: {e}")))?;
        }
        for (field, value) in [("larger", &self.larger), ("smaller", &self.smaller)] {
            let size = bare(value, &[">", "<"]);
            if !size.is_empty() && parse_size(size).is_none() {
                return Err((field, format!("Not a size: {size} (use 10k, 5M, 1G)")));
            }
        }
        for (field, value) in [("newer", &self.newer), ("older", &self.older)] {
            let age = bare(value, &["newer:", "older:"]);
            if !age.is_empty() {
                parse_age(age).map_err(|e| (field, e))?;
            }
        }
        saved_criteria(&search, now).map_err(|e| ("name", e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_and_age_words() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(100 * 86_400);
        let c = criteria("*.log", "", ">10k <1M newer:7d older:1d", now).unwrap();
        assert_eq!(c.min_size, Some(10_240));
        assert_eq!(c.max_size, Some(1 << 20));
        assert_eq!(c.modified_after, Some(now - Duration::from_secs(7 * 86_400)));
        assert_eq!(c.modified_before, Some(now - Duration::from_secs(86_400)));
        assert!(c.content.is_none());
        assert!(!c.archives);
        assert!(criteria("*", "", "archives >1k", now).unwrap().archives);
    }

    #[test]
    fn names_and_contents_can_be_regular_expressions() {
        let now = SystemTime::now();
        let c = criteria(r"re:^img-\d+\.jpe?g$", r"re:TODO\(\w+\)", "", now).unwrap();
        assert!(c.name.matches("IMG-12.jpeg") && !c.name.matches("img-x.jpg"));
        assert!(c.content.is_some());
        assert!(criteria("*", "re:(", "", now).unwrap_err().contains("regular expression"));
        assert!(criteria("re:[", "", "", now).is_err());
    }

    #[test]
    fn mistakes_are_explained() {
        let now = SystemTime::now();
        assert!(criteria("*", "", ">lots", now).unwrap_err().contains("Not a size"));
        assert!(criteria("*", "", "newer:2q", now).unwrap_err().contains("Not an age"));
        assert!(criteria("*", "", "big", now).unwrap_err().contains("Not understood"));
    }

    #[test]
    fn saved_searches_are_described() {
        let search = SavedSearch {
            name: "big logs".into(),
            mask: "*.log".into(),
            content: "error".into(),
            filters: ">1M".into(),
            case_sensitive: false,
        };
        assert_eq!(describe(&search), "big logs  (*.log, containing \"error\", >1M)");
        assert!(saved_criteria(&search, SystemTime::now()).unwrap().content.is_some());
    }

    #[test]
    fn the_form_becomes_the_words_the_old_questions_took() {
        let form = SearchForm {
            name: "*.rs;*.toml".into(),
            content: r"TODO\(\w+\)".into(),
            larger: ">10k".into(),
            newer: "7d".into(),
            regex_content: true,
            case_sensitive: true,
            archives: true,
            ..SearchForm::default()
        };
        let search = form.to_search();
        assert_eq!(search.mask, "*.rs;*.toml");
        assert_eq!(search.content, r"re:TODO\(\w+\)");
        assert_eq!(search.filters, ">10k newer:7d archives");
        assert!(search.case_sensitive);
        assert_eq!(SearchForm::from_search(&search).larger, "10k");
        assert!(SearchForm::from_search(&search).regex_content);
        assert!(form.criteria(SystemTime::now()).unwrap().archives);
    }

    #[test]
    fn the_regular_expression_check_box_adds_the_prefix_once() {
        let mut form =
            SearchForm { name: r"^img-\d+$".into(), regex_name: true, ..Default::default() };
        assert_eq!(form.to_search().mask, r"re:^img-\d+$");
        form.name = r"re:^img".into();
        assert_eq!(form.to_search().mask, "re:^img");
        let empty = SearchForm::default();
        assert_eq!(empty.to_search().mask, "*");
    }

    #[test]
    fn case_sensitive_changes_the_text_match() {
        let now = SystemTime::now();
        let mut form = SearchForm { content: "Todo".into(), ..Default::default() };
        let how = |f: &SearchForm| format!("{:?}", f.criteria(now).unwrap().content.unwrap());
        // Case-insensitive text is matched with a regular expression; exact
        // case with a plain byte search.
        assert!(how(&form).contains("Regex"));
        form.case_sensitive = true;
        assert!(how(&form).contains("Literal"));
    }

    #[test]
    fn a_mistake_names_the_field() {
        let now = SystemTime::now();
        let wrong = |form: SearchForm| form.criteria(now).unwrap_err().0;
        assert_eq!(wrong(SearchForm { larger: "lots".into(), ..Default::default() }), "larger");
        assert_eq!(wrong(SearchForm { older: "2q".into(), ..Default::default() }), "older");
        assert_eq!(
            wrong(SearchForm { content: "(".into(), regex_content: true, ..Default::default() }),
            "content"
        );
        assert_eq!(
            wrong(SearchForm { name: "[".into(), regex_name: true, ..Default::default() }),
            "name"
        );
    }
}
