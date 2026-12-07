//! CSV export of the hit lists, ported from FileData._writePage and friends in
//! main.dart.  The output matches the Dart csv package's ListToCsvConverter:
//! rows joined by "\r\n" with no trailing newline, fields quoted only when they
//! contain a comma, quote or line break.

use std::io::Write;
use std::path::Path;

use crate::domains::{fmt_exp, DomainDisplay};
use crate::{AnnotationType, Domain, Hit, SigCategory};

pub type Rows = Vec<Vec<String>>;

pub fn header() -> Vec<String> {
    ["Format:", "Sequence E-value", "HitName", "(QueryName, E-value, QueryStart, QueryEnd)*", "ANNOTATIONS:", "(Name, E=value, Start, End)*"]
        .map(String::from)
        .to_vec()
}

/// Export names InterPro entries of any type by their Pfam name when they have
/// one (unlike the on-screen label, which only does that for domains).
fn export_name<'a>(d: &'a Domain, display: &DomainDisplay) -> &'a str {
    if d.source == AnnotationType::Interpro && display.pfam_names && !d.pfam_name.is_empty() {
        &d.pfam_name
    } else {
        &d.name
    }
}

fn annotations(out: &mut Vec<String>, domains: &[Domain], display: &DomainDisplay) {
    out.push("ANNOTATIONS:".into());
    for d in domains.iter().filter(|d| display.is_visible(d)) {
        out.extend([export_name(d, display).to_owned(), fmt_exp(d.dom_evalue), d.seq_start.to_string(), d.seq_end.to_string()]);
    }
}

/// One row for a hit on a list page: queries with their E-values, then the
/// domain-structure annotations (_exportHit).
pub fn hit_row(hit: &Hit, display: &DomainDisplay) -> Vec<String> {
    let mut out = vec![fmt_exp(hit.seq_evalue), hit.name.clone()];
    for q in &hit.queries {
        out.extend([q.name.clone(), fmt_exp(q.dom_evalue), q.seq_start.to_string(), q.seq_end.to_string()]);
    }
    annotations(&mut out, &hit.structure_domains, display);
    out
}

/// The row for the sequence page: queries without E-values, then all of the
/// sequence's annotations (_exportSequence).
pub fn sequence_row(hit: &Hit, display: &DomainDisplay) -> Vec<String> {
    let mut out = vec![fmt_exp(hit.seq_evalue), hit.name.clone()];
    for q in &hit.queries {
        out.extend([q.name.clone(), q.seq_start.to_string(), q.seq_end.to_string()]);
    }
    annotations(&mut out, &hit.domains, display);
    out
}

/// Hits in the given order (all-hits and subtree E-value pages).
pub fn hits_by_evalue<'a>(hits: impl IntoIterator<Item = &'a Hit>, display: &DomainDisplay) -> Rows {
    std::iter::once(header()).chain(hits.into_iter().map(|h| hit_row(h, display))).collect()
}

/// Hits grouped by domain structure, a blank row after each group (structure pages).
pub fn hits_by_structure(categories: &[SigCategory], hits: &[Hit], structures: &[String], display: &DomainDisplay) -> Rows {
    let mut rows = vec![header()];
    for c in categories {
        rows.push(vec![format!("{} Hits with Domain Structure {}", c.hits.len(), structures[c.signature as usize])]);
        rows.extend(c.hits.iter().map(|&i| hit_row(&hits[i as usize], display)));
        rows.push(Vec::new());
    }
    rows
}

pub fn sequence(hit: &Hit, display: &DomainDisplay) -> Rows {
    vec![header(), sequence_row(hit, display)]
}

fn field(f: &str) -> String {
    if f.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", f.replace('"', "\"\""))
    } else {
        f.to_owned()
    }
}

pub fn to_csv(rows: &Rows) -> String {
    rows.iter().map(|r| r.iter().map(|f| field(f)).collect::<Vec<_>>().join(",")).collect::<Vec<_>>().join("\r\n")
}

/// Writes the rows to `path`, replacing any existing file.
pub fn write_csv(path: &Path, rows: &Rows) -> std::io::Result<()> {
    let mut f = std::fs::File::create(path)?;
    f.write_all(to_csv(rows).as_bytes())?;
    f.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::IEntryType;

    fn dom(name: &str, start: u32, end: u32, e: f64) -> Domain {
        Domain {
            name: name.into(),
            clan: String::new(),
            description: String::new(),
            hmm_length: 50,
            seq_start: start,
            seq_end: end,
            hmm_start: 1,
            hmm_end: 50,
            dom_evalue: e,
            full_match_start: true,
            full_match_end: true,
            from_blast: false,
            source: AnnotationType::Hmmer,
            ip_short: String::new(),
            ip_long: String::new(),
            pfam_name: String::new(),
            i_type: IEntryType::Other,
        }
    }

    fn hit() -> Hit {
        let mut site = dom("IPR1", 5, 6, 1.0);
        site.source = AnnotationType::Interpro;
        site.i_type = IEntryType::Site;
        site.pfam_name = "PfSite".into();
        Hit {
            name: "sp|P1|X".into(),
            sequence: "MK".into(),
            description: "a, \"quoted\" protein".into(),
            taxid: 9606,
            seq_length: 100,
            seq_evalue: 1.2e-30,
            structure_domains: vec![dom("PF1", 1, 40, 3e-10), site.clone()],
            domains: vec![dom("PF1", 1, 40, 3e-10), dom("PF2", 50, 90, 2.0), site],
            queries: vec![dom("q1", 2, 39, 4.56e-12)],
        }
    }

    #[test]
    fn hit_and_sequence_rows() {
        let d = DomainDisplay::default();
        let h = hit();
        assert_eq!(
            hit_row(&h, &d),
            ["1.20e-30", "sp|P1|X", "q1", "4.56e-12", "2", "39", "ANNOTATIONS:", "PF1", "3.00e-10", "1", "40", "PfSite", "1.00e+0", "5", "6"]
        );
        let hidden = DomainDisplay { show_site: false, pfam_names: false, ..Default::default() };
        assert_eq!(hit_row(&h, &hidden)[6..], ["ANNOTATIONS:", "PF1", "3.00e-10", "1", "40"]);
        assert_eq!(sequence_row(&h, &d)[..6], ["1.20e-30", "sp|P1|X", "q1", "2", "39", "ANNOTATIONS:"]);
        assert_eq!(sequence_row(&h, &d).len(), 6 + 3 * 4);
    }

    #[test]
    fn structure_groups_and_csv_encoding() {
        let d = DomainDisplay::default();
        let hits = vec![hit()];
        let cats = vec![SigCategory { signature: 0, hits: vec![0] }];
        let rows = hits_by_structure(&cats, &hits, &["PF1 PfSite".into()], &d);
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[1], ["1 Hits with Domain Structure PF1 PfSite"]);
        assert!(rows[3].is_empty());
        let csv = to_csv(&rows);
        assert!(csv.starts_with("Format:,Sequence E-value,HitName,\"(QueryName, E-value, QueryStart, QueryEnd)*\",ANNOTATIONS:,\"(Name, E=value, Start, End)*\"\r\n"), "{csv}");
        assert!(csv.ends_with("\r\n")); // the blank row after the group
        assert_eq!(field("a, \"b\""), "\"a, \"\"b\"\"\"");
    }

    #[test]
    fn writes_file() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("out.csv");
        write_csv(&p, &hits_by_evalue(&[hit()], &DomainDisplay::default())).unwrap();
        let s = std::fs::read_to_string(&p).unwrap();
        assert_eq!(s.lines().count(), 2);
        assert!(write_csv(&dir.path().join("missing/dir/out.csv"), &vec![]).is_err());
    }
}
