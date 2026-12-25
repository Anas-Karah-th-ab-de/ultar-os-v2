//! The Internet Printing Protocol's encoding (IPP/1.1, RFC 8010) for the two operations the
//! service needs: `Get-Printer-Attributes` (what the printer takes) and `Print-Job` (the
//! document follows the attributes). Answers are read defensively: every length is checked,
//! nothing panics, unknown attributes are kept as bytes.

/// IPP version 1.1 (every IPP Everywhere printer takes it).
const VERSION: [u8; 2] = [1, 1];
/// `Print-Job`.
pub const PRINT_JOB: u16 = 0x0002;
/// `Get-Printer-Attributes`.
pub const GET_PRINTER_ATTRIBUTES: u16 = 0x000b;

/// Delimiter and value tags (RFC 8010 §3.5).
pub mod tag {
    /// `operation-attributes-tag`.
    pub const OPERATION: u8 = 0x01;
    /// `job-attributes-tag`.
    pub const JOB: u8 = 0x02;
    /// `end-of-attributes-tag`.
    pub const END: u8 = 0x03;
    /// `integer`.
    pub const INTEGER: u8 = 0x21;
    /// `boolean`.
    pub const BOOLEAN: u8 = 0x22;
    /// `enum`.
    pub const ENUM: u8 = 0x23;
    /// `resolution`.
    pub const RESOLUTION: u8 = 0x32;
    /// `rangeOfInteger`.
    pub const RANGE: u8 = 0x33;
    /// `nameWithoutLanguage`.
    pub const NAME: u8 = 0x42;
    /// `keyword`.
    pub const KEYWORD: u8 = 0x44;
    /// `uri`.
    pub const URI: u8 = 0x45;
    /// `charset`.
    pub const CHARSET: u8 = 0x47;
    /// `naturalLanguage`.
    pub const LANGUAGE: u8 = 0x48;
    /// `mimeMediaType`.
    pub const MIME: u8 = 0x49;
}

/// One attribute with its values (each with its value tag).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attr {
    /// The group it stood in.
    pub group: u8,
    /// Its name.
    pub name: String,
    /// Its values.
    pub values: Vec<(u8, Vec<u8>)>,
}

impl Attr {
    /// The values that are text (keywords, names, MIME types, text).
    pub fn strings(&self) -> impl Iterator<Item = &str> {
        self.values
            .iter()
            .filter(|(t, _)| (0x40..0x50).contains(t))
            .filter_map(|(_, v)| std::str::from_utf8(v).ok())
    }

    /// The first value as an integer or enum.
    pub fn int(&self) -> Option<i32> {
        self.values
            .iter()
            .find(|(t, v)| matches!(*t, tag::INTEGER | tag::ENUM) && v.len() == 4)
            .map(|(_, v)| i32::from_be_bytes([v[0], v[1], v[2], v[3]]))
    }

    /// The first value as a boolean.
    pub fn boolean(&self) -> Option<bool> {
        self.values
            .iter()
            .find(|(t, v)| *t == tag::BOOLEAN && v.len() == 1)
            .map(|(_, v)| v[0] != 0)
    }

    /// The resolutions in dots per inch (cross-feed direction; dots per cm converted).
    pub fn resolutions(&self) -> Vec<u32> {
        self.values
            .iter()
            .filter(|(t, v)| *t == tag::RESOLUTION && v.len() == 9)
            .map(|(_, v)| {
                let x = u32::from_be_bytes([v[0], v[1], v[2], v[3]]);
                if v[8] == 4 {
                    (x * 254 + 50) / 100
                } else {
                    x
                }
            })
            .collect()
    }
}

/// A request being written.
pub struct Request {
    out: Vec<u8>,
    group: u8,
}

impl Request {
    /// A request for `operation` with the attributes every request has (RFC 8011 §4.1.4):
    /// charset, language, the printer's URI and the requesting user's name.
    pub fn new(operation: u16, id: u32, printer_uri: &str) -> Self {
        let mut out = Vec::with_capacity(512);
        out.extend_from_slice(&VERSION);
        out.extend_from_slice(&operation.to_be_bytes());
        out.extend_from_slice(&id.to_be_bytes());
        out.push(tag::OPERATION);
        let mut r = Self {
            out,
            group: tag::OPERATION,
        };
        r.value(tag::CHARSET, "attributes-charset", b"utf-8");
        r.value(tag::LANGUAGE, "attributes-natural-language", b"en");
        r.value(tag::URI, "printer-uri", printer_uri.as_bytes());
        // no person's name leaves the device
        r.value(tag::NAME, "requesting-user-name", b"ultar");
        r
    }

    /// Starts the group `group` (a delimiter tag) unless it is the current one.
    pub fn group(&mut self, group: u8) -> &mut Self {
        if self.group != group {
            self.out.push(group);
            self.group = group;
        }
        self
    }

    /// One attribute with one value (`name` empty: one more value of the last one).
    pub fn value(&mut self, value_tag: u8, name: &str, value: &[u8]) -> &mut Self {
        let name_len = u16::try_from(name.len()).unwrap_or(0);
        let value = &value[..value.len().min(usize::from(u16::MAX))];
        self.out.push(value_tag);
        self.out.extend_from_slice(&name_len.to_be_bytes());
        self.out
            .extend_from_slice(&name.as_bytes()[..usize::from(name_len)]);
        self.out
            .extend_from_slice(&(value.len() as u16).to_be_bytes());
        self.out.extend_from_slice(value);
        self
    }

    /// An integer attribute.
    pub fn int(&mut self, name: &str, value: i32) -> &mut Self {
        self.value(tag::INTEGER, name, &value.to_be_bytes())
    }

    /// The finished request (the document, if any, follows these bytes).
    pub fn finish(mut self) -> Vec<u8> {
        self.out.push(tag::END);
        self.out
    }
}

/// The attributes the service asks a printer for.
pub const WANTED: [&str; 12] = [
    "printer-info",
    "printer-make-and-model",
    "printer-name",
    "document-format-supported",
    "color-supported",
    "sides-supported",
    "pwg-raster-document-resolution-supported",
    "printer-is-accepting-jobs",
    "pwg-raster-document-sheet-back",
    "page-ranges-supported",
    "printer-uri-supported",
    "uri-security-supported",
];

/// `Get-Printer-Attributes` for the attributes of [`WANTED`].
pub fn printer_attributes(id: u32, printer_uri: &str) -> Vec<u8> {
    let mut r = Request::new(GET_PRINTER_ATTRIBUTES, id, printer_uri);
    for (i, name) in WANTED.iter().enumerate() {
        let first = if i == 0 { "requested-attributes" } else { "" };
        r.value(tag::KEYWORD, first, name.as_bytes());
    }
    r.finish()
}

/// What a job asks of the printer.
pub struct JobTicket<'a> {
    /// The job's name (the document's name).
    pub name: &'a str,
    /// `application/pdf` or `image/pwg-raster`.
    pub mime: &'a str,
    /// Copies.
    pub copies: u32,
    /// `color` or `monochrome`.
    pub color: bool,
    /// Both sides (long edge).
    pub duplex: bool,
    /// Turned over the short edge instead (with `duplex`).
    pub short_edge: bool,
    /// The pages the printer is to print, first and last of each part (empty: all).
    pub ranges: &'a [(u32, u32)],
    /// The paper by its name (PWG 5101.1); what is another size is fitted to it.
    pub media: &'a str,
    /// `print-quality`: 3 draft, 4 normal, 5 high.
    pub quality: i32,
}

/// The attributes of `Print-Job`; the document's data follows them.
pub fn print_job(id: u32, printer_uri: &str, job: &JobTicket<'_>) -> Vec<u8> {
    let mut r = Request::new(PRINT_JOB, id, printer_uri);
    let name: String = job.name.chars().take(255).collect();
    r.value(tag::NAME, "job-name", name.as_bytes());
    r.value(tag::MIME, "document-format", job.mime.as_bytes());
    r.group(tag::JOB);
    r.int("copies", i32::try_from(job.copies).unwrap_or(1));
    let sides: &[u8] = match (job.duplex, job.short_edge) {
        (true, false) => b"two-sided-long-edge",
        (true, true) => b"two-sided-short-edge",
        _ => b"one-sided",
    };
    r.value(tag::KEYWORD, "sides", sides);
    for (i, (first, last)) in job.ranges.iter().enumerate() {
        let name = if i == 0 { "page-ranges" } else { "" };
        let mut range = first.to_be_bytes().to_vec();
        range.extend_from_slice(&last.to_be_bytes());
        r.value(tag::RANGE, name, &range);
    }
    let mode: &[u8] = if job.color { b"color" } else { b"monochrome" };
    r.value(tag::KEYWORD, "print-color-mode", mode);
    // a printer that knows one of them not prints as it does by itself (no fidelity is asked)
    r.value(tag::KEYWORD, "media", job.media.as_bytes());
    r.value(tag::KEYWORD, "print-scaling", b"auto-fit");
    r.value(tag::ENUM, "print-quality", &job.quality.to_be_bytes());
    r.finish()
}

/// An answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    /// `status-code`; below 0x0100 is success.
    pub status: u16,
    /// `request-id`.
    pub id: u32,
    /// The attributes in their order.
    pub attrs: Vec<Attr>,
}

impl Response {
    /// Whether the operation succeeded.
    pub fn ok(&self) -> bool {
        self.status < 0x0100
    }

    /// The attribute `name` (the first one with it).
    pub fn get(&self, name: &str) -> Option<&Attr> {
        self.attrs.iter().find(|a| a.name == name)
    }
}

fn take<'a>(input: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
    let (head, rest) = (input.get(..n)?, input.get(n..)?);
    *input = rest;
    Some(head)
}

fn short(input: &mut &[u8]) -> Option<usize> {
    take(input, 2).map(|b| usize::from(u16::from_be_bytes([b[0], b[1]])))
}

/// Reads an answer (at most 1000 attributes).
pub fn parse(bytes: &[u8]) -> Option<Response> {
    parse_with_rest(bytes).map(|(r, _)| r)
}

/// Reads an answer or a request (its operation in place of the status) and gives what follows
/// the attributes (a request's document).
pub fn parse_with_rest(bytes: &[u8]) -> Option<(Response, &[u8])> {
    let mut input = bytes;
    take(&mut input, 2)?;
    let status = short(&mut input)? as u16;
    let id = take(&mut input, 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))?;
    let mut attrs: Vec<Attr> = Vec::new();
    let mut group = 0;
    loop {
        let &t = input.first()?;
        input = &input[1..];
        if t == tag::END {
            break;
        }
        if t < 0x10 {
            group = t;
            continue;
        }
        let name_len = short(&mut input)?;
        let name = std::str::from_utf8(take(&mut input, name_len)?)
            .ok()?
            .to_owned();
        let value_len = short(&mut input)?;
        let value = take(&mut input, value_len)?.to_vec();
        if name.is_empty() {
            attrs.last_mut()?.values.push((t, value));
        } else if attrs.len() < 1000 {
            attrs.push(Attr {
                group,
                name,
                values: vec![(t, value)],
            });
        } else {
            return None;
        }
    }
    Some((Response { status, id, attrs }, input))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_is_encoded_as_rfc_8010_says() {
        let bytes = printer_attributes(7, "ipp://10.0.0.2:631/ipp/print");
        assert_eq!(&bytes[..8], &[1, 1, 0, 0x0b, 0, 0, 0, 7]);
        assert_eq!(bytes[8], tag::OPERATION);
        // first attribute: charset utf-8
        assert_eq!(bytes[9], tag::CHARSET);
        assert_eq!(&bytes[10..12], &[0, 18]);
        assert_eq!(&bytes[12..30], b"attributes-charset");
        assert_eq!(&bytes[30..32], &[0, 5]);
        assert_eq!(&bytes[32..37], b"utf-8");
        assert_eq!(*bytes.last().unwrap(), tag::END);
        // read back with the answer's reader: the same attributes
        let r = parse(&bytes).unwrap();
        let wanted: Vec<&str> = r.get("requested-attributes").unwrap().strings().collect();
        assert_eq!(wanted, WANTED);
        assert_eq!(
            r.get("requesting-user-name").unwrap().strings().next(),
            Some("ultar")
        );
    }

    #[test]
    fn a_print_job_names_format_copies_and_sides() {
        let job = JobTicket {
            name: "Brief.pdf",
            mime: "application/pdf",
            copies: 2,
            color: false,
            duplex: true,
            short_edge: false,
            ranges: &[],
            media: "iso_a5_148x210mm",
            quality: 5,
        };
        let r = parse(&print_job(9, "ipp://h:631/ipp/print", &job)).unwrap();
        assert_eq!(r.id, 9);
        let format = r.get("document-format").unwrap();
        assert_eq!(format.strings().next(), Some("application/pdf"));
        assert_eq!(format.group, tag::OPERATION);
        let copies = r.get("copies").unwrap();
        assert_eq!((copies.int(), copies.group), (Some(2), tag::JOB));
        assert_eq!(
            r.get("sides").unwrap().strings().next(),
            Some("two-sided-long-edge")
        );
        assert_eq!(
            r.get("print-color-mode").unwrap().strings().next(),
            Some("monochrome")
        );
        assert!(r.get("page-ranges").is_none(), "all pages: nothing said");
        let media = r.get("media").unwrap();
        assert_eq!(media.strings().next(), Some("iso_a5_148x210mm"));
        let quality = r.get("print-quality").unwrap();
        assert_eq!(quality.values, [(tag::ENUM, vec![0, 0, 0, 5])]);
        let part = JobTicket {
            short_edge: true,
            ranges: &[(2, 4), (7, 7)],
            ..job
        };
        let r = parse(&print_job(9, "ipp://h:631/ipp/print", &part)).unwrap();
        assert_eq!(
            r.get("sides").unwrap().strings().next(),
            Some("two-sided-short-edge")
        );
        let ranges = r.get("page-ranges").unwrap();
        assert_eq!(ranges.group, tag::JOB);
        let bytes: Vec<_> = ranges.values.iter().map(|(t, v)| (*t, v.clone())).collect();
        assert_eq!(bytes[0], (tag::RANGE, vec![0, 0, 0, 2, 0, 0, 0, 4]));
        assert_eq!(bytes[1], (tag::RANGE, vec![0, 0, 0, 7, 0, 0, 0, 7]));
    }

    #[test]
    fn answers_are_read_defensively() {
        let mut answer = vec![1, 1, 0, 0, 0, 0, 0, 3, tag::OPERATION, 0x04];
        let mut attr = |t: u8, name: &str, value: &[u8]| {
            answer.push(t);
            answer.extend_from_slice(&(name.len() as u16).to_be_bytes());
            answer.extend_from_slice(name.as_bytes());
            answer.extend_from_slice(&(value.len() as u16).to_be_bytes());
            answer.extend_from_slice(value);
        };
        attr(
            tag::RESOLUTION,
            "pwg-raster-document-resolution-supported",
            &[0, 0, 1, 44, 0, 0, 1, 44, 3],
        );
        attr(tag::RESOLUTION, "", &[0, 0, 0, 236, 0, 0, 0, 236, 4]);
        attr(tag::BOOLEAN, "color-supported", &[1]);
        attr(tag::INTEGER, "job-id", &[0, 0, 0, 42]);
        answer.push(tag::END);
        let r = parse(&answer).unwrap();
        assert!(r.ok() && r.id == 3);
        let res = r.get("pwg-raster-document-resolution-supported").unwrap();
        assert_eq!(res.resolutions(), [300, 599]);
        assert_eq!(r.get("color-supported").unwrap().boolean(), Some(true));
        assert_eq!(r.get("job-id").unwrap().int(), Some(42));
        for cut in 0..answer.len() {
            assert!(parse(&answer[..cut]).is_none(), "cut at {cut}");
        }
        let mut orphan = answer[..10].to_vec();
        orphan.extend_from_slice(&[tag::KEYWORD, 0, 0, 0, 1, b'x', tag::END]);
        assert!(parse(&orphan).is_none(), "a further value without a first");
    }
}
