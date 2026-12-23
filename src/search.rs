//! Normalize the searchable text once on the worker, outside the input path.
use crate::graph::Node;

#[derive(Debug)]
pub struct SearchEntry {
    name: String,
    location: String,
    detail: String,
    steps: String,
    types: String,
}

impl From<&Node> for SearchEntry {
    fn from(node: &Node) -> Self {
        let mut steps = String::new();
        for step in &node.steps {
            steps.push_str(&step.label);
            steps.push('\n');
            steps.push_str(&step.text);
            steps.push('\n');
        }
        Self {
            name: node.name.to_lowercase(),
            location: format!(
                "{}\n{}\n{}",
                node.domain,
                node.kind.label(),
                node.at.as_ref().map_or("", |at| &at.file)
            )
            .to_lowercase(),
            detail: node.detail.as_deref().unwrap_or_default().to_lowercase(),
            steps: steps.to_lowercase(),
            types: [
                node.output.as_deref(),
                node.input.as_deref(),
                node.error.as_deref(),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join("\n")
            .to_lowercase(),
        }
    }
}

impl SearchEntry {
    fn rank(&self, term: &str) -> Option<u8> {
        if self.name == term {
            return Some(0);
        }
        if self.name.starts_with(term) {
            return Some(1);
        }
        if self.name.contains(term) || self.detail.contains(term) {
            return Some(2);
        }
        if self.location.contains(term) {
            return Some(3);
        }
        if self.steps.contains(term) {
            return Some(4);
        }
        self.types.contains(term).then_some(5)
    }

    pub fn matches(&self, query: &str) -> Option<u8> {
        if query.is_empty() {
            return Some(0);
        }
        if let Some(rank) = self.rank(query) {
            return Some(rank);
        }
        if !query.contains(' ') || query.contains(" /") {
            return None;
        }
        query.split_whitespace().try_fold(6u8, |score, term| {
            Some(score.saturating_add(self.rank(term)?))
        })
    }
}
