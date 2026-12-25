//! What pages draw with: the pictures, forms, patterns and fonts their content names, also those
//! inside the forms and patterns it draws. Programs give many pages one dictionary of resources
//! (LibreOffice one for the whole document): through it a picture that only a blacked page showed
//! would stay in the file. It is found here and not taken over.

use super::super::layer::{entry_dict, resources};
use super::{raw, references, DEPTH};
use hayro::hayro_syntax::content::UntypedIter;
use hayro::hayro_syntax::object::{Array, Dict, Name, Object, ObjectIdentifier, Stream};
use hayro::hayro_syntax::Pdf;
use std::collections::BTreeSet;

/// The kinds of resources.
const KINDS: [&[u8]; 7] = [
    b"XObject",
    b"Pattern",
    b"Font",
    b"ExtGState",
    b"Shading",
    b"ColorSpace",
    b"Properties",
];
/// Entries of a note or a field that lead to what lies above it or elsewhere.
const AWAY: [&[u8]; 4] = [b"Parent", b"P", b"Dest", b"A"];

/// The objects some pages draw with.
pub(super) struct Drawn<'a> {
    pdf: &'a Pdf,
    found: BTreeSet<ObjectIdentifier>,
}

/// The operators of a page. (Not the page's own way to them: it would keep those of every page.)
fn operators(page: &Dict<'_>) -> Vec<u8> {
    let mut all = Vec::new();
    let mut take = |s: Stream<'_>| {
        all.extend_from_slice(&s.decoded().unwrap_or_default());
        all.push(b'\n');
    };
    match page.get::<Array<'_>>(b"Contents") {
        Some(parts) => parts.iter::<Stream<'_>>().for_each(take),
        None => page
            .get::<Stream<'_>>(b"Contents")
            .into_iter()
            .for_each(&mut take),
    }
    all
}

impl<'a> Drawn<'a> {
    pub fn new(pdf: &'a Pdf) -> Drawn<'a> {
        let found = BTreeSet::new();
        Drawn { pdf, found }
    }

    /// Adds what `page`, its notes and its fields draw with.
    pub fn page(&mut self, page: &Dict<'_>) {
        let own = resources(self.pdf, page).unwrap_or_default();
        self.content(&operators(page), &own, 0);
        if let Some(notes) = page.get::<Array<'_>>(b"Annots") {
            self.value(notes.data(), &own, 0);
        }
    }

    /// Adds what the document's fields draw with.
    pub fn fields(&mut self) {
        let xref = self.pdf.xref();
        let form = xref.get::<Dict<'_>>(xref.root_id());
        let form = form.and_then(|root| root.get::<Dict<'_>>(b"AcroForm"));
        if let Some(own) = form.and_then(|f| raw::value(f.data(), b"DR").map(<[u8]>::to_vec)) {
            self.value(&own, b"", 0);
        }
    }

    /// The pictures, forms, patterns and fonts that are not among `others`.
    pub fn but(&self, others: &Drawn<'_>) -> Vec<ObjectIdentifier> {
        let shows = |id: &ObjectIdentifier| match self.pdf.xref().get::<Object<'_>>(*id) {
            Some(Object::Stream(s)) => {
                let kind = s.dict().get::<Name<'_>>(b"Subtype");
                let form = matches!(kind.as_deref(), Some(b"Image" | b"Form"));
                form || s.dict().contains_key(b"PatternType")
            }
            Some(Object::Dict(d)) => d.get::<Name<'_>>(b"Type").as_deref() == Some(b"Font"),
            _ => false,
        };
        let only = self.found.difference(&others.found).copied();
        only.filter(shows).collect()
    }

    /// What `operators` name in the resources `around` them.
    fn content(&mut self, operators: &[u8], around: &[u8], depth: usize) {
        if depth > DEPTH {
            return;
        }
        let mut names = BTreeSet::new();
        let mut all = UntypedIter::new(operators);
        while let Some(one) = all.next() {
            names.extend(one.operands().filter_map(|operand| match operand {
                Object::Name(name) => Some(name.to_vec()),
                _ => None,
            }));
        }
        for kind in KINDS {
            let dict = entry_dict(self.pdf, around, kind).unwrap_or_default();
            for (name, value) in raw::entries(&dict).unwrap_or_default() {
                if names.contains(&name) {
                    self.value(value, around, depth);
                }
            }
        }
    }

    /// Everything the raw text of a value leads to.
    fn value(&mut self, value: &[u8], around: &[u8], depth: usize) {
        let mut look = Vec::new();
        references(value, &mut look, 0);
        for r in look {
            self.object(r.into(), around, depth + 1);
        }
    }

    fn object(&mut self, id: ObjectIdentifier, around: &[u8], depth: usize) {
        if depth > DEPTH || !self.found.insert(id) {
            return;
        }
        let (dict, stream) = match self.pdf.xref().get::<Object<'_>>(id) {
            Some(Object::Stream(s)) => (s.dict().clone(), Some(s)),
            Some(Object::Dict(d)) => (d, None),
            Some(Object::Array(a)) => return self.value(a.data(), around, depth),
            _ => return,
        };
        // (a link leads to a page: that one draws for itself)
        let page = dict.get::<Name<'_>>(b"Type");
        if matches!(page.as_deref(), Some(b"Page" | b"Pages")) {
            return;
        }
        // a form or a tile draws with its own resources, or with those around it
        let draws = stream.filter(|_| dict.contains_key(b"BBox"));
        if let Some(form) = &draws {
            let own = entry_dict(self.pdf, dict.data(), b"Resources");
            let operators = form.decoded().unwrap_or_default();
            self.content(&operators, own.as_deref().unwrap_or(around), depth + 1);
        }
        for (key, value) in raw::entries(dict.data()).unwrap_or_default() {
            let named = draws.is_some() && key == b"Resources";
            if !named && !AWAY.contains(&key.as_slice()) {
                self.value(value, around, depth);
            }
        }
    }
}
