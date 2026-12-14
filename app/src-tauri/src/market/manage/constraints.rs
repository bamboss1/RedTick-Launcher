//! Conservative tri-state checks. A range we don't understand is not a conflict.

fn digits(text: &str) -> Option<[u32; 4]> {
    let mut parts = [0; 4];
    for (i, s) in text.split('+').next()?.split('.').enumerate() {
        *parts.get_mut(i)? = s.parse().ok()?;
    }
    Some(parts)
}
fn atom(version: &str, rule: &str) -> Option<bool> {
    if matches!(rule, "" | "*" | "x" | "X") {
        return Some(true);
    }
    if rule.strip_prefix('=').unwrap_or(rule) == version {
        return Some(true);
    }
    let value = digits(version)?;
    if rule.starts_with(['[', '(']) && rule.ends_with([']', ')']) {
        let body = &rule[1..rule.len() - 1];
        if let Some((left, right)) = body.split_once(',') {
            let a = left.trim();
            let b = right.trim();
            let lo = a.is_empty()
                || if rule.starts_with('[') {
                    value >= digits(a)?
                } else {
                    value > digits(a)?
                };
            let hi = b.is_empty()
                || if rule.ends_with(']') {
                    value <= digits(b)?
                } else {
                    value < digits(b)?
                };
            return Some(lo && hi);
        }
        return Some(value == digits(body)?);
    }
    let raw = rule.trim_start_matches(['<', '>', '~', '^', '=']);
    let op = &rule[..rule.len() - raw.len()];
    if let Some(prefix) = raw
        .strip_suffix(".*")
        .or_else(|| raw.strip_suffix(".x"))
        .or_else(|| raw.strip_suffix(".X"))
    {
        let count = prefix.split('.').count();
        return matches!(op, "" | "=")
            .then_some(value.get(..count)? == digits(prefix)?.get(..count)?);
    }
    let target = digits(raw)?;
    match op {
        "=" | "" => Some(value == target),
        ">" => Some(value > target),
        ">=" => Some(value >= target),
        "<" => Some(value < target),
        "<=" => Some(value <= target),
        "~" => Some(
            value >= target
                && value[0] == target[0]
                && (!raw.contains('.') || value[1] == target[1]),
        ),
        "^" => {
            let n = target.iter().position(|&v| v != 0)?;
            Some(value >= target && value[..=n] == target[..=n])
        }
        _ => None,
    }
}
pub(super) fn matches(version: &str, range: &str) -> Option<bool> {
    let mut answer = Some(false);
    for expression in range.split("||") {
        let expr = expression.trim();
        if expr.is_empty() {
            return Some(true);
        }
        let result = if expr.starts_with(['[', '(']) {
            atom(version, expr)
        } else {
            expr.split_whitespace()
                .try_fold(true, |ok, part| Some(ok && atom(version, part)?))
        };
        match result {
            Some(true) => return Some(true),
            None => answer = None,
            Some(false) => {}
        }
    }
    answer
}
#[cfg(test)]
mod tests {
    use super::matches;
    #[test]
    fn common_ranges_and_unknown_versions() {
        for (version, range, expected) in [
            ("1.20.1", ">=1.20 <1.21", Some(true)),
            ("1.21.1", "1.20.x || 1.21.*", Some(true)),
            ("0.20.1", "^0.19.3", Some(false)),
            ("26.4", "~26.2", Some(false)),
            ("47.4.28", "[47.0,48)", Some(true)),
            ("21.1.268", "[,21.1.268)", Some(false)),
            ("26.2", "[26.2.0]", Some(true)),
            ("1.3.5+build.12", ">=1.3", Some(true)),
            ("26.3-snapshot-3", ">=26.2", None),
            ("1.2", "unsupported", None),
        ] {
            assert_eq!(matches(version, range), expected, "{version} {range}");
        }
    }
}
