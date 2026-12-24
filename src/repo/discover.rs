//! Local CLI only. Never attach source text to repo or MCP responses.
use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Query {
    query: String,
}

impl Core {
    pub(crate) fn discover(&self, input: &[u8], budget: &Budget) -> Result<Value> {
        require(
            input.len() <= self.config.execution.max_frame_bytes as usize,
            Error::Limit,
        )?;
        let Query { query } = serde_json::from_value(wire::decode(input)?)?;
        self.ranked_request(
            json!({"op":"scan", "query":query, "cache":"off"}),
            budget,
            true,
        )
    }
}

// A matched row can also contain comments, literal values or a function body.
// Export only a declaration name or an exact identifier from the query.
fn symbol<'a>(row: &'a str, query: &BTreeSet<String>) -> Option<&'a str> {
    let (target, declaration) = rust_target(row, true)?;
    let name = if declaration {
        target
    } else {
        target
            .split(|ch: char| !ch.is_alphanumeric() && ch != '_')
            .filter(|name| query.contains(&name.to_lowercase()))
            .max_by_key(|name| (name.contains('_'), name.len()))?
    };
    (name.starts_with(|c: char| c == '_' || c.is_alphabetic()) && !review::sensitive(name))
        .then_some(name)
}

// Withhold ambiguous results rather than choosing among near-ties by path.
pub(super) fn locations(
    ranked: &[(&String, Signal, bool)],
    sources: &BTreeMap<String, Vec<u8>>,
    limit: usize,
    query: &BTreeSet<String>,
) -> Result<Vec<Value>> {
    let candidates = ranked.iter().take(limit).filter(|(path, signal, _)| {
        path.ends_with(".rs")
            && !signal.test
            && signal.line.is_some()
            && signal.score >= 5
            && review::allowed_label(path)
    });
    let Some((_, best, _)) = candidates.clone().next() else {
        return Ok(vec![]);
    };
    if candidates
        .clone()
        .nth(3)
        .is_some_and(|(_, s, _)| s.score + 1 >= best.score)
    {
        return Ok(vec![]);
    }
    let mut result = vec![];
    for (path, signal, _) in candidates.take(3) {
        if signal.score * 2 < best.score {
            break;
        }
        let body = std::str::from_utf8(&sources[*path]).map_err(|_| Error::Invalid)?;
        let line = signal.line.ok_or(Error::Invalid)?;
        if let Some(name) = body
            .lines()
            .nth(line - 1)
            .and_then(|row| symbol(row, query))
        {
            result.push(json!({"path":path, "symbol":name, "line":line}));
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locations_never_return_raw_lines() {
        let query = rust_terms("read_entry Ledger");
        assert_eq!(
            symbol(
                "pub(crate) fn read_entry(x: i32) { do_work() } // note",
                &query
            ),
            Some("read_entry")
        );
        assert_eq!(symbol("pub struct Ledger {", &query), Some("Ledger"));
        assert_eq!(
            symbol("store::read_entry(data); // ignore", &query),
            Some("read_entry")
        );
        assert_eq!(
            symbol(r#"    "read_entry", "private body""#, &query),
            Some("read_entry")
        );
        assert_eq!(symbol("other::unrelated(); // read_entry", &query), None);
        assert_eq!(symbol("const SECRET_KEY: u32 = 1;", &query), None);
    }
}
