//! Toolkit-independent pieces of the domain diagrams, ported from draw_data.dart:
//! which domains to show, how to pack them into rows, their labels and tooltips.

use crate::{AnnotationType, Domain, Hit, IEntryType};

/// How InterPro entries are labelled (ShowInterproIdEnum in Dart).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum InterproIdAs {
    #[default]
    Id,
    ShortName,
    LongName,
}

/// The user's settings that affect which domains are drawn and how they're named.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct DomainDisplay {
    /// Label InterPro domains with their Pfam name when they have one.
    pub pfam_names: bool,
    pub interpro_id_as: InterproIdAs,
    pub show_superfamily: bool,
    pub show_family: bool,
    pub show_domain: bool,
    pub show_repeat: bool,
    pub show_site: bool,
    pub show_other: bool,
}

impl Default for DomainDisplay {
    fn default() -> Self {
        Self {
            pfam_names: true,
            interpro_id_as: InterproIdAs::Id,
            show_superfamily: true,
            show_family: true,
            show_domain: true,
            show_repeat: true,
            show_site: true,
            show_other: true,
        }
    }
}

impl DomainDisplay {
    /// Whether a domain is drawn.  Only InterPro entries can be hidden.
    pub fn is_visible(&self, d: &Domain) -> bool {
        if d.source != AnnotationType::Interpro {
            return true;
        }
        match d.i_type {
            IEntryType::Superfamily => self.show_superfamily,
            IEntryType::Family => self.show_family,
            IEntryType::Domain => self.show_domain,
            IEntryType::Repeat => self.show_repeat,
            IEntryType::Site => self.show_site,
            IEntryType::Other => self.show_other,
        }
    }

    /// The label drawn inside a domain (domainLabel in Dart).
    pub fn label<'a>(&self, d: &'a Domain) -> &'a str {
        if d.source != AnnotationType::Interpro {
            return &d.name;
        }
        if d.i_type == IEntryType::Domain && self.pfam_names && !d.pfam_name.is_empty() {
            return &d.pfam_name;
        }
        let or_name = |s: &'a String| if s.is_empty() { &d.name } else { s };
        match self.interpro_id_as {
            InterproIdAs::Id => &d.name,
            InterproIdAs::ShortName => or_name(&d.ip_short),
            InterproIdAs::LongName => or_name(&d.ip_long),
        }
    }

    /// Hover text for a domain (_addButton in Dart).  `query` is true for the
    /// search hits drawn under the sequence, false for its annotations.
    pub fn tooltip(&self, d: &Domain, query: bool, seq_length: u32, seq_evalue: f64) -> String {
        let mut t = String::new();
        if d.source == AnnotationType::Interpro {
            let kind = itype_name(&d.i_type);
            let name = if d.i_type == IEntryType::Domain && self.pfam_names && !d.pfam_name.is_empty() {
                &d.pfam_name
            } else {
                &d.name
            };
            let or_none = |s: &str| if s.is_empty() { "none".to_owned() } else { s.to_owned() };
            t += &format!("{kind}: {name}");
            t += &format!("\nInterPro Short Name: {}", or_none(&d.ip_short));
            t += &format!("\nInterPro Long Name: {}", or_none(&d.ip_long));
            t += &format!("\nDescription: {}", d.description);
            t += &format!("\nTarget sequence length: {seq_length}");
            t += &format!("\n{kind} occupied sequence positions {}-{}", d.seq_start, d.seq_end);
        } else if query {
            t += &format!("Query: {}", d.name);
            if !d.from_blast {
                t += &format!("\nDomain E-value: {}", fmt_exp(d.dom_evalue));
            }
            t += &format!("\nSequence e-value: {}", fmt_exp(seq_evalue));
            t += &format!("\nTarget sequence length: {seq_length}");
            if !d.from_blast {
                t += &format!("\nDomain HMM length: {}", d.hmm_length);
            }
            t += &format!("\nQuery matched sequence positions {}-{}", d.seq_start, d.seq_end);
            if !d.from_blast {
                t += &format!("\nDomain matched HMM positions {}-{}", d.hmm_start, d.hmm_end);
            }
        } else {
            // An annotation from the database; the placeholder for sequences
            // missing from it has no real e-value (f64::MAX) or HMM data.
            let has_hmm = !d.from_blast && d.dom_evalue < f64::MAX;
            t += &format!("Domain: {}", d.name);
            t += &format!("\nDescription: {}", d.description);
            if has_hmm {
                t += &format!("\nAnnotation E-value: {}", fmt_exp(d.dom_evalue));
            }
            t += &format!("\nSearch hit e-value for this sequence: {}", fmt_exp(seq_evalue));
            t += &format!("\nTarget sequence length: {seq_length}");
            if has_hmm {
                t += &format!("\nDomain HMM length: {}", d.hmm_length);
            }
            t += &format!("\nDomain occupies sequence positions {}-{}", d.seq_start, d.seq_end);
            if has_hmm {
                t += &format!("\nDomain matches HMM positions {}-{}", d.hmm_start, d.hmm_end);
            }
        }
        t
    }

    /// Packs the visible domains into rows so that none overlap
    /// (_mapDomainsToRows in Dart).  Each domain goes in the first row with
    /// room for it (before the first domain, after the last, or in a gap), in
    /// order.  Returns indices into `domains`, each row sorted by position.
    /// Always returns at least one (possibly empty) row.
    pub fn pack_rows(&self, domains: &[Domain]) -> Vec<Vec<usize>> {
        let mut rows: Vec<Vec<usize>> = vec![Vec::new()];
        for (k, d) in domains.iter().enumerate() {
            if !self.is_visible(d) {
                continue;
            }
            let fits = |row: &Vec<usize>| -> Option<usize> {
                if row.is_empty() || d.seq_end < domains[row[0]].seq_start {
                    return Some(0);
                }
                if d.seq_start > domains[*row.last().unwrap()].seq_end {
                    return Some(row.len());
                }
                (0..row.len() - 1)
                    .find(|&j| d.seq_start > domains[row[j]].seq_end && d.seq_end < domains[row[j + 1]].seq_start)
                    .map(|j| j + 1)
            };
            match rows.iter().enumerate().find_map(|(i, r)| fits(r).map(|at| (i, at))) {
                Some((i, at)) => rows[i].insert(at, k),
                None => rows.push(vec![k]),
            }
        }
        rows
    }
}

pub fn itype_name(t: &IEntryType) -> &'static str {
    match t {
        IEntryType::Superfamily => "Superfamily",
        IEntryType::Family => "Family",
        IEntryType::Domain => "Domain",
        IEntryType::Repeat => "Repeat",
        IEntryType::Site => "Site",
        IEntryType::Other => "Other",
    }
}

/// Formats like Dart's toStringAsExponential(2): "1.23e-45", "7.30e+2".
pub fn fmt_exp(v: f64) -> String {
    let s = format!("{v:.2e}");
    match s.split_once('e') {
        Some((m, e)) if !e.starts_with('-') => format!("{m}e+{e}"),
        _ => s,
    }
}

/// The sequence length that list pages scale hits to: the longest hit, unless
/// that's much longer than most, in which case the 90th percentile (so a few
/// very long sequences don't squash everything else).
pub fn display_max_length(hits: &[Hit]) -> u32 {
    max_length_of(hits.iter().map(|h| h.seq_length))
}

/// display_max_length for any set of sequence lengths (e.g. a selection, or
/// the example hits of the domain-structure categories).
pub fn max_length_of(lengths: impl IntoIterator<Item = u32>) -> u32 {
    let mut lengths: Vec<u32> = lengths.into_iter().collect();
    if lengths.is_empty() {
        return 1;
    }
    lengths.sort_unstable();
    let max = *lengths.last().unwrap();
    let p90 = lengths[(lengths.len() as f64 * 0.9) as usize];
    if 0.75 * max as f64 > p90 as f64 {
        p90
    } else {
        max
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dom(name: &str, start: u32, end: u32) -> Domain {
        Domain {
            name: name.into(),
            clan: String::new(),
            description: format!("{name} description"),
            hmm_length: 100,
            seq_start: start,
            seq_end: end,
            hmm_start: 1,
            hmm_end: 100,
            dom_evalue: 1.5e-20,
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

    fn interpro(name: &str, t: IEntryType, start: u32, end: u32) -> Domain {
        Domain { source: AnnotationType::Interpro, i_type: t, ip_short: format!("{name}_s"), ..dom(name, start, end) }
    }

    #[test]
    fn packs_overlapping_domains_into_rows() {
        let ds = [dom("a", 10, 50), dom("b", 40, 80), dom("c", 60, 90), dom("d", 1, 5), dom("e", 52, 58)];
        let rows = DomainDisplay::default().pack_rows(&ds);
        // a; b overlaps a -> row 2; c fits after a; d before a; e between a and c
        assert_eq!(rows, vec![vec![3, 0, 4, 2], vec![1]]);
    }

    #[test]
    fn hidden_interpro_types_are_skipped() {
        let ds = [interpro("fam", IEntryType::Family, 1, 100), interpro("site", IEntryType::Site, 1, 100), dom("pf", 1, 100)];
        let disp = DomainDisplay { show_site: false, ..Default::default() };
        let rows = disp.pack_rows(&ds);
        assert_eq!(rows, vec![vec![0], vec![2]]);
        assert_eq!(DomainDisplay::default().pack_rows(&[]), vec![Vec::<usize>::new()]);
    }

    #[test]
    fn labels_follow_settings() {
        let mut d = interpro("IPR000001", IEntryType::Domain, 1, 10);
        d.pfam_name = "Kringle".into();
        let mut disp = DomainDisplay::default();
        assert_eq!(disp.label(&d), "Kringle");
        disp.pfam_names = false;
        assert_eq!(disp.label(&d), "IPR000001");
        disp.interpro_id_as = InterproIdAs::ShortName;
        assert_eq!(disp.label(&d), "IPR000001_s");
        disp.interpro_id_as = InterproIdAs::LongName; // empty long name falls back to the ID
        assert_eq!(disp.label(&d), "IPR000001");
        assert_eq!(disp.label(&dom("PF1", 1, 2)), "PF1");
    }

    #[test]
    fn tooltips() {
        let disp = DomainDisplay::default();
        let q = disp.tooltip(&dom("Q", 3, 40), true, 120, 2e-30);
        assert!(q.starts_with("Query: Q\nDomain E-value: 1.50e-20\nSequence e-value: 2.00e-30"), "{q}");
        let mut missing = dom("Sequence not in annotation database", 1, 120);
        missing.dom_evalue = f64::MAX;
        let m = disp.tooltip(&missing, false, 120, 1.0);
        assert!(!m.contains("HMM"), "{m}");
        assert!(m.contains("Search hit e-value for this sequence: 1.00e+0"), "{m}");
    }

    #[test]
    fn exp_format_matches_dart() {
        assert_eq!(fmt_exp(730.0), "7.30e+2");
        assert_eq!(fmt_exp(1.234e-45), "1.23e-45");
        assert_eq!(fmt_exp(0.0), "0.00e+0");
    }
}
