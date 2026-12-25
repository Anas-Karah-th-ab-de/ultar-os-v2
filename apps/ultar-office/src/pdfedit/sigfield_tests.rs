//! A document's own signature fields: found, filled with a look, and what they ask for.

use super::sign::{self, Signing};
use super::tests::{arc, classic, colour, page_doc, STAMP};
use super::*;
use crate::pdf::PdfDoc;

const WHO: Signing<'static> = Signing {
    name: "",
    stamp: STAMP,
};
/// A black box as the look of a signature.
const LOOK: &[u8] = b"0 g 0 0 60 20 re f";

fn marks_of(bytes: &[u8]) -> PageMarks {
    PdfDoc::open(bytes.to_vec()).expect("opens").marks()
}

/// A form with an empty signature field (object 5, `more` its other entries) and two text
/// fields: `name` (6) and `address.city` (7, below 8).
fn form(more: &str) -> Vec<u8> {
    let mut objects = page_doc("/Annots [5 0 R 6 0 R 7 0 R] ");
    objects[0] = "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [5 0 R 6 0 R 8 0 R] >> >>";
    let field = format!("<< /Type /Annot /Subtype /Widget /FT /Sig /T (Mieter) /F 4 /Rect [20 20 80 40] /P 3 0 R {more} >>");
    objects.push(Box::leak(field.into_boxed_str()));
    objects.extend([
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /Rect [20 60 120 80] /P 3 0 R >>",
        "<< /Type /Annot /Subtype /Widget /Parent 8 0 R /FT /Tx /T (city) /Rect [20 90 120 110] /P 3 0 R >>",
        "<< /T (address) /Kids [7 0 R] >>",
    ]);
    classic(&objects)
}

fn signed(base: &[u8]) -> Result<Vec<u8>, EditError> {
    let field = marks_of(base).signatures[0].id;
    let prepared = sign::prepare_field(&arc(base.to_vec()), field, &WHO, LOOK)?;
    Ok(prepared.finish(&[0x30, 0x01, 0x05]).expect("fits"))
}

#[test]
fn an_empty_signature_field_is_found_and_filled_where_it_stands() {
    let base = form("");
    let marks = marks_of(&base);
    assert_eq!((marks.fields.len(), marks.signatures.len()), (2, 1));
    let field = &marks.signatures[0];
    assert!(field.name == "Mieter" && !field.signed);
    assert_eq!(
        (field.rect, field.size),
        ([20.0, 20.0, 80.0, 40.0], (60.0, 20.0))
    );
    let out = signed(&base).expect("signed");
    assert!(out.starts_with(&base));
    let after = marks_of(&out);
    assert_eq!(after.signatures.len(), 1, "no second field");
    assert!(after.signatures[0].signed);
    assert_eq!(colour(&out, 0, 50, 30), (0, 0, 0), "the look is shown");
    let text = String::from_utf8_lossy(&out[base.len()..]).into_owned();
    assert!(
        text.contains("/SigFlags 3") && text.contains("/F 132"),
        "{text}"
    );
    assert!(!text.contains("/Reference"), "nothing is locked: {text}");
    // the signature covers the whole file but its own bytes
    let all = sign::signatures(&out);
    assert_eq!(all.len(), 1);
    assert!(sign::covered_digest(&out, all[0].0).is_some());
    // a field is signed once
    assert_eq!(signed(&out).err(), Some(EditError::Missing));
    // and what is no signature field takes no signature
    let other = after.fields[0].id;
    let wrong = sign::prepare_field(&arc(base), other, &WHO, LOOK);
    assert_eq!(wrong.err(), Some(EditError::Missing));
}

#[test]
fn a_value_that_stands_in_the_parent_goes_there() {
    let mut objects = page_doc("/Annots [5 0 R] ");
    objects[0] = "<< /Type /Catalog /Pages 2 0 R /AcroForm 7 0 R >>";
    objects.extend([
        "<< /Type /Annot /Subtype /Widget /Parent 6 0 R /Rect [20 20 80 40] /P 3 0 R >>",
        "<< /FT /Sig /T (Chef) /Kids [5 0 R] >>",
        "<< /Fields [6 0 R] /SigFlags 1 >>",
    ]);
    let base = classic(&objects);
    let out = signed(&base).expect("signed");
    let marks = marks_of(&out);
    assert!(marks.signatures[0].signed && marks.signatures[0].name == "Chef");
    let tail = String::from_utf8_lossy(&out[base.len()..]).into_owned();
    let parent = tail.find("\n6 0 obj").expect("the parent again");
    assert!(tail[parent..].contains("/V "), "{tail}");
    let form = tail.find("\n7 0 obj").expect("the form again");
    assert!(tail[form..].contains("/SigFlags 3") && !tail[form..].contains("/SigFlags 1"));
}

#[test]
fn a_signature_locks_the_fields_its_field_names() {
    let locked = |lock: &str| {
        let out = signed(&form(&format!("/Lock << /Type /SigFieldLock {lock} >>")));
        let out = out.expect("signed");
        let fields = marks_of(&out).fields;
        (fields[0].read_only, fields[1].read_only, out)
    };
    let (name, city, out) = locked("/Action /All");
    assert!(name && city);
    let text = String::from_utf8_lossy(&out).into_owned();
    assert!(text.contains("/TransformMethod /FieldMDP"), "{text}");
    assert!(text.contains("/Action /All >> /Data 1 0 R"), "{text}");
    // a name stands for the fields below it
    let (name, city, out) = locked("/Action /Include /Fields [(address)]");
    assert!(!name && city);
    let text = String::from_utf8_lossy(&out).into_owned();
    assert!(
        text.contains("/Action /Include /Fields [(address)]"),
        "{text}"
    );
    let (name, city, _) = locked("/Action /Exclude /Fields [(address.city)]");
    assert!(name && !city);
    // an empty field locks nothing yet
    let before = marks_of(&form("/Lock << /Action /All >>"));
    assert!(before.fields.iter().all(|f| !f.read_only));
}

#[test]
fn a_field_that_asks_for_more_is_not_signed() {
    let asks = |sv: &str| signed(&form(&format!("/SV << /Type /SV {sv} >>"))).err();
    // wishes are no musts, and these musts are met
    assert_eq!(asks("/Reasons [(I agree)]"), None);
    assert_eq!(
        asks("/Ff 67 /Filter /Adobe.PPKLite /SubFilter [/ETSI.CAdES.detached] /DigestMethod [(SHA256)]"),
        None
    );
    for sv in [
        "/Ff 2 /SubFilter [/adbe.pkcs7.detached]",
        "/Ff 8 /Reasons [(I agree)]",
        "/Ff 64 /DigestMethod [(SHA512)]",
        "/MDP << /P 2 >>",
        "/TimeStamp << /URL (http://example.invalid) /Ff 1 >>",
        "/Cert << /Ff 2 >>",
    ] {
        assert_eq!(asks(sv), Some(EditError::Unfit), "{sv}");
    }
}
