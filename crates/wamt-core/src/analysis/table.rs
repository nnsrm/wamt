use serde::{Deserialize, Serialize};

/// A table is the shared output shape of every report. The CLI renders it as
/// text, the GUI renders it as rows, a plugin produces one over JSON. One type,
/// three consumers.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Table {
    pub title: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

impl Table {
    pub fn new(title: impl Into<String>, columns: &[&str]) -> Self {
        Self {
            title: title.into(),
            columns: columns.iter().map(|c| (*c).to_string()).collect(),
            rows: Vec::new(),
        }
    }

    pub fn push(&mut self, row: impl IntoIterator<Item = String>) {
        self.rows.push(row.into_iter().collect());
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Monospace, column-aligned text. Widths are computed from the widest
    /// value in each column, which is why we need two passes.
    pub fn render(&self) -> String {
        let mut widths: Vec<usize> = self.columns.iter().map(|c| c.chars().count()).collect();
        for row in &self.rows {
            for (i, cell) in row.iter().enumerate() {
                if i < widths.len() {
                    widths[i] = widths[i].max(cell.chars().count());
                }
            }
        }

        let mut out = String::new();
        out.push_str(&self.title);
        out.push('\n');

        let line = |cells: &[String]| -> String {
            let mut s = String::new();
            for (i, cell) in cells.iter().enumerate() {
                let w = *widths.get(i).unwrap_or(&0);
                s.push_str(&format!("{cell:<w$}  "));
            }
            s.trim_end().to_string()
        };

        out.push_str(&line(&self.columns));
        out.push('\n');
        out.push_str(
            &"-".repeat(
                self.columns
                    .iter()
                    .enumerate()
                    .map(|(i, _)| widths[i] + 2)
                    .sum::<usize>()
                    .saturating_sub(2),
            ),
        );
        out.push('\n');
        for row in &self.rows {
            out.push_str(&line(row));
            out.push('\n');
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_line_up() {
        let mut t = Table::new("x", &["name", "hours"]);
        t.push(vec!["MMSNET001".into(), "01:00:00".into()]);
        t.push(vec!["TSSTEN006".into(), "12:34:56".into()]);
        let rendered = t.render();
        assert!(rendered.contains("MMSNET001  01:00:00"));
        assert!(rendered.contains("TSSTEN006  12:34:56"));
    }
}
