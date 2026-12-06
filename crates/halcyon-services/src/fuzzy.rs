//! Fast case-insensitive `fzf`/`nucleo`-style fuzzy subsequence scorer for Command Launcher search.

/// Scores how well `query` matches `candidate`.
///
/// Returns `Some(score)` where higher is better, or `None` if `query` is not a subsequence.
#[must_use]
pub fn fuzzy_score(query: &str, candidate: &str) -> Option<i32> {
    let q_trim = query.trim();
    if q_trim.is_empty() {
        return Some(0);
    }

    let q_chars: Vec<char> = q_trim.chars().map(|c| c.to_ascii_lowercase()).collect();
    let c_orig: Vec<char> = candidate.chars().collect();
    let c_lower: Vec<char> = c_orig.iter().map(|c| c.to_ascii_lowercase()).collect();

    if q_chars.len() > c_lower.len() {
        return None;
    }

    // Fast exact/prefix boost.
    let mut score: i32 = 0;
    if c_lower == q_chars {
        score += 200;
    } else if c_lower.starts_with(&q_chars) {
        score += 120;
    }

    let mut qi = 0usize;
    let mut prev_match: Option<usize> = None;
    let mut consecutive = 0i32;

    for (ci, &ch) in c_lower.iter().enumerate() {
        if qi < q_chars.len() && ch == q_chars[qi] {
            let mut char_bonus = 16;

            if ci == 0 {
                char_bonus += 24;
            } else {
                let prev = c_orig[ci - 1];
                if matches!(prev, ' ' | '-' | '_' | '/' | '\\' | '.') {
                    char_bonus += 20;
                } else if prev.is_ascii_lowercase() && c_orig[ci].is_ascii_uppercase() {
                    char_bonus += 18;
                }
            }

            if let Some(pm) = prev_match {
                if ci == pm + 1 {
                    consecutive += 1;
                    char_bonus += 14 + consecutive * 4;
                } else {
                    consecutive = 0;
                    let gap = (ci - pm - 1) as i32;
                    char_bonus -= (gap * 2).min(18);
                }
            }

            score += char_bonus;
            prev_match = Some(ci);
            qi += 1;
        }
    }

    if qi == q_chars.len() {
        // Favor tighter matches slightly over very long strings.
        let len_penalty = ((c_lower.len().saturating_sub(q_chars.len())) as i32).min(40);
        Some(score - len_penalty)
    } else {
        None
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn prefix_and_camel_case_rank_above_sparse_subsequence() {
        let exact = fuzzy_score("term", "Terminal").unwrap();
        let boundary = fuzzy_score("wt", "Windows Terminal").unwrap();
        let sparse = fuzzy_score("wt", "PowerPoint Viewer").unwrap();
        assert!(exact > sparse);
        assert!(boundary > sparse);
        assert!(fuzzy_score("zzz", "Windows Terminal").is_none());
    }
}
