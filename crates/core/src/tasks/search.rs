use std::{fmt, str::FromStr};

use crate::{AppError, Result, ids::TaskKey};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchTerm {
    Text(String),
    Number(i64),
    Id(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchQuery {
    terms: Vec<SearchTerm>,
}

impl SearchQuery {
    pub fn text_terms(&self) -> impl Iterator<Item = &str> {
        self.terms.iter().filter_map(|term| match term {
            SearchTerm::Text(text) => Some(text.as_str()),
            _ => None,
        })
    }

    pub fn numbers(&self) -> Vec<i64> {
        self.terms
            .iter()
            .filter_map(|term| match term {
                SearchTerm::Number(number) => Some(*number),
                _ => None,
            })
            .collect()
    }

    pub fn ids(&self) -> Vec<String> {
        self.terms
            .iter()
            .filter_map(|term| match term {
                SearchTerm::Id(id) => Some(id.clone()),
                _ => None,
            })
            .collect()
    }

    pub fn has_exact_terms(&self) -> bool {
        self.terms
            .iter()
            .any(|term| matches!(term, SearchTerm::Number(_) | SearchTerm::Id(_)))
    }

    pub fn match_expression(&self) -> Option<String> {
        let mut phrases: Vec<String> = Vec::new();
        let push = |chars: &[char], phrases: &mut Vec<String>| {
            let phrase = format!(
                "\"{}\"",
                chars.iter().collect::<String>().replace('"', "\"\"")
            );
            if !phrases.contains(&phrase) {
                phrases.push(phrase);
            }
        };
        for text in self.text_terms() {
            let chars: Vec<char> = text.chars().collect();
            let width = if chars.len() < 6 {
                3
            } else {
                (chars.len() / 2).max(4)
            };
            for window in chars.windows(width) {
                push(window, &mut phrases);
            }
            if chars.len() > width {
                push(&chars, &mut phrases);
            }
        }
        if phrases.is_empty() {
            None
        } else {
            Some(phrases.join(" OR "))
        }
    }
}

impl FromStr for SearchQuery {
    type Err = AppError;

    fn from_str(input: &str) -> Result<Self> {
        let terms = parse_search_query(input);
        for term in &terms {
            if let SearchTerm::Text(text) = term
                && text.chars().count() < 3
            {
                return Err(AppError::validation(format!(
                    "search term '{text}' needs at least 3 characters"
                )));
            }
        }
        Ok(Self { terms })
    }
}

impl fmt::Display for SearchQuery {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let rendered: Vec<String> = self
            .terms
            .iter()
            .map(|term| match term {
                SearchTerm::Text(text) if text.chars().any(char::is_whitespace) => {
                    format!("\"{text}\"")
                }
                SearchTerm::Text(text) => text.clone(),
                SearchTerm::Number(number) => format!("={number}"),
                SearchTerm::Id(id) => format!("={id}"),
            })
            .collect();
        formatter.write_str(&rendered.join(" "))
    }
}

fn is_digits(value: &str) -> bool {
    !value.is_empty() && value.chars().all(|character| character.is_ascii_digit())
}

fn tokenize(input: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for character in input.chars() {
        if character == '"' {
            quoted = !quoted;
        } else if character.is_whitespace() && !quoted {
            if !current.is_empty() {
                tokens.push(std::mem::take(&mut current));
            }
        } else {
            current.push(character);
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

fn parse_term(token: &str) -> Option<SearchTerm> {
    if let Some(rest) = token.strip_prefix('=') {
        let value = rest.trim();
        if value.is_empty() {
            return None;
        }
        if is_digits(value) {
            return value.parse::<i64>().ok().map(SearchTerm::Number);
        }
        if let Ok(key) = TaskKey::parse(value) {
            return Some(SearchTerm::Id(key.into_string()));
        }
        return Some(SearchTerm::Text(value.to_lowercase()));
    }
    Some(SearchTerm::Text(token.to_lowercase()))
}

pub fn parse_search_query(input: &str) -> Vec<SearchTerm> {
    tokenize(input)
        .iter()
        .filter_map(|token| parse_term(token))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn expands_short_terms_into_trigrams_and_the_whole_term() {
        let query = SearchQuery::from_str("port").unwrap();
        assert_eq!(
            query.match_expression().as_deref(),
            Some("\"por\" OR \"ort\" OR \"port\"")
        );
    }

    #[test]
    fn expands_six_character_terms_into_four_character_substrings() {
        let query = SearchQuery::from_str("дампом").unwrap();
        let expression = query.match_expression().unwrap();
        assert!(
            expression.contains("\"дамп\" OR \"ампо\" OR \"мпом\""),
            "{expression}"
        );
        assert!(expression.ends_with("OR \"дампом\""), "{expression}");
    }

    #[test]
    fn expands_long_terms_into_half_length_substrings() {
        let query = SearchQuery::from_str("опечатки").unwrap();
        let expression = query.match_expression().unwrap();
        assert!(expression.contains("\"чатк\" OR \"атки\""), "{expression}");
        assert!(expression.ends_with("OR \"опечатки\""), "{expression}");
    }

    #[test]
    fn escapes_double_quotes_in_a_term() {
        let query = SearchQuery {
            terms: vec![SearchTerm::Text("a\"bc".to_owned())],
        };
        assert_eq!(
            query.match_expression().as_deref(),
            Some("\"a\"\"b\" OR \"\"\"bc\" OR \"a\"\"bc\"")
        );
    }

    #[test]
    fn rejects_terms_shorter_than_three_characters() {
        let error = SearchQuery::from_str("ab").unwrap_err();
        assert_eq!(
            error.message(),
            "search term 'ab' needs at least 3 characters"
        );
    }

    #[test]
    fn classifies_task_ids_with_the_strict_parser() {
        assert_eq!(
            parse_search_query("=log-1"),
            [SearchTerm::Id("LOG-1".to_owned())]
        );
        assert_eq!(
            parse_search_query("=LOG-DOC-1"),
            [SearchTerm::Text("log-doc-1".to_owned())]
        );
        assert_eq!(
            parse_search_query("=log_1"),
            [SearchTerm::Text("log_1".to_owned())]
        );
    }

    #[test]
    fn renders_terms_back_into_a_query() {
        let query = SearchQuery::from_str("=29 =LOG-4 \"add button\"").unwrap();
        assert_eq!(query.to_string(), "=29 =LOG-4 \"add button\"");
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(128))]

        #[test]
        fn rendered_terms_parse_back_unchanged(terms in prop::collection::vec(prop_oneof![
            "[a-z]{3,8}",
            (1i64..1000).prop_map(|number| format!("={number}")),
            "[a-z]{2,4}-[0-9]{1,4}".prop_map(|id| format!("={}", id.to_uppercase())),
        ], 1..5)) {
            let input = terms.join(" ");
            let query = SearchQuery::from_str(&input).expect("valid query");
            let rendered = query.to_string();
            let reparsed = SearchQuery::from_str(&rendered).expect("rendered query");
            prop_assert_eq!(query, reparsed);
        }
    }
}
