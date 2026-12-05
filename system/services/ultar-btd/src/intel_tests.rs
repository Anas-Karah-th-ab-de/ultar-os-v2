use super::*;
use std::collections::VecDeque;

/// A controller in its bootloader: answers version and secure send, starts on the reset command.
struct Fake {
    image: u8,
    sbe: u8,
    variant: u32,
    out: VecDeque<Vec<u8>>,
    pieces: Vec<(u8, usize)>,
    received: Vec<u8>,
    boot_addr: Option<u32>,
    ddc: Vec<Vec<u8>>,
    reject: bool,
    downloading: bool,
}

impl Fake {
    fn new(sbe: u8, variant: u32) -> Fake {
        Fake {
            image: 1,
            sbe,
            variant,
            out: VecDeque::new(),
            pieces: vec![],
            received: vec![],
            boot_addr: None,
            ddc: vec![],
            reject: false,
            downloading: false,
        }
    }

    fn complete(&mut self, opcode: u16, params: &[u8]) {
        let [lo, hi] = opcode.to_le_bytes();
        let mut e = vec![hci::H4_EVT, 0x0e, 4 + params.len() as u8, 1, lo, hi, 0];
        e.extend_from_slice(params);
        self.out.push_back(e);
    }

    fn version(&self) -> Vec<u8> {
        let mut p = Vec::new();
        let mut tlv = |k: u8, v: &[u8]| {
            p.push(k);
            p.push(v.len() as u8);
            p.extend_from_slice(v);
        };
        tlv(0x10, &0x0200_0910u32.to_le_bytes()); // type 0x910, step 2 -> "0291"
        tlv(0x11, &0x0200_0910u32.to_le_bytes());
        tlv(0x12, &(self.variant << 16).to_le_bytes());
        tlv(0x1c, &[self.image]);
        tlv(0x2f, &[self.sbe]);
        if self.image == 2 {
            tlv(0x50, b"pci\0");
        }
        p
    }
}

impl Link for Fake {
    fn send(&mut self, packet: &[u8]) -> bool {
        let opcode = u16::from_le_bytes([packet[1], packet[2]]);
        let params = packet[4..].to_vec();
        assert_eq!(packet[3] as usize, params.len());
        match opcode {
            OP_READ_VERSION => {
                let v = self.version();
                self.complete(opcode, &v);
            }
            OP_SECURE_SEND => {
                self.pieces.push((params[0], params.len() - 1));
                if params[0] == 1 {
                    self.downloading = true;
                    assert_eq!(
                        (params.len() - 1) % 4,
                        0,
                        "a data piece is not a multiple of four"
                    );
                    self.received.extend_from_slice(&params[1..]);
                }
                self.complete(opcode, &[]);
            }
            OP_RESET => {
                self.downloading = false;
                self.boot_addr = Some(u32::from_le_bytes([
                    params[4], params[5], params[6], params[7],
                ]));
                self.image = if self.variant >= 0x1e && self.image == 1 {
                    2
                } else {
                    3
                };
                self.out.push_back(vec![hci::H4_EVT, 0xff, 1, 0x02]);
            }
            OP_DDC_WRITE => {
                self.ddc.push(params);
                self.complete(opcode, &[]);
            }
            other => panic!("unexpected command {other:#06x}"),
        }
        true
    }

    fn receive(&mut self, _timeout: Duration) -> Option<Vec<u8>> {
        if self.out.is_empty() && self.downloading {
            // all pieces answered and nothing else to say: the download result
            return Some(vec![
                hci::H4_EVT,
                0xff,
                5,
                0x06,
                u8::from(self.reject),
                0x09,
                0xfc,
                0,
            ]);
        }
        self.out.pop_front()
    }
}

/// An image: RSA header, optionally the ECDSA header, then commands (one carries the boot address).
fn image(ecdsa: bool) -> (Vec<u8>, Vec<u8>) {
    let mut f = vec![0u8; 644];
    f[8..12].copy_from_slice(&0x0001_0000u32.to_le_bytes());
    if ecdsa {
        let mut h = vec![0u8; 320];
        h[8..12].copy_from_slice(&0x0002_0000u32.to_le_bytes());
        f.extend_from_slice(&h);
    }
    let mut body = Vec::new();
    let mut cmd = |op: u16, params: &[u8]| {
        body.extend_from_slice(&op.to_le_bytes());
        body.push(params.len() as u8);
        body.extend_from_slice(params);
    };
    cmd(0xfc0e, &[0x00, 0x10, 0x04, 0x00, 9]); // 8 octets: on a boundary
    cmd(0xfc8e, &[1, 2]); // 5 octets: not
    cmd(0xfc8e, &[3; 4]); // 7 -> 12: on a boundary again
    for _ in 0..40 {
        cmd(0xfc8e, &[7; 13]); // 16 each; more than one command's worth of 252
    }
    f.extend_from_slice(&body);
    (f, body)
}

#[test]
fn file_names() {
    let v = Version::parse(&Fake::new(0, 0x1c).version()).unwrap();
    assert_eq!((v.image, v.sbe, v.variant()), (1, 0, 0x1c));
    assert_eq!(v.file_stem(), "intel/ibt-0291-0291");
    let mut two = Fake::new(1, 0x1e);
    assert_eq!(
        Version::parse(&two.version()).unwrap().file_stem(),
        "intel/ibt-0291-0291-iml"
    );
    two.image = 2;
    assert_eq!(
        Version::parse(&two.version()).unwrap().file_stem(),
        "intel/ibt-0291-0291-pci"
    );
    assert_eq!(Version::parse(&[0x37, 0x0b, 0, 0]), None); // the old fixed layout
    assert_eq!(Version::parse(&[0x10, 9, 1]), None);
}

#[test]
fn rsa_image_is_sent_whole_and_started_at_its_address() {
    let mut c = Fake::new(0, 0x1c);
    let (file, body) = image(false);
    let ddc = vec![3, 0x0b, 0x00, 0x01, 2, 0x26, 0x00];
    let out = bring_up(&mut c, &|n| match n {
        "intel/ibt-0291-0291.sfi" => Some(file.clone()),
        "intel/ibt-0291-0291.ddc" => Some(ddc.clone()),
        _ => None,
    });
    assert_eq!(
        out,
        Outcome::Loaded(vec![
            "intel/ibt-0291-0291.sfi".into(),
            "intel/ibt-0291-0291.ddc".into()
        ])
    );
    assert_eq!(
        &c.pieces[..5],
        &[(0, 128), (3, 252), (3, 4), (2, 252), (2, 4)]
    );
    assert_eq!(c.received, body);
    assert!(c.pieces.iter().all(|p| p.1 <= 252));
    assert_eq!(c.boot_addr, Some(0x0004_1000));
    assert_eq!(c.ddc, vec![vec![3, 0x0b, 0x00, 0x01], vec![2, 0x26, 0x00]]);
}

#[test]
fn ecdsa_and_two_stages() {
    let mut c = Fake::new(1, 0x1e);
    let (file, _) = image(true);
    let out = bring_up(&mut c, &|n| n.ends_with(".sfi").then(|| file.clone()));
    assert_eq!(
        out,
        Outcome::Loaded(vec![
            "intel/ibt-0291-0291-iml.sfi".into(),
            "intel/ibt-0291-0291-pci.sfi".into()
        ])
    );
    assert_eq!(&c.pieces[..3], &[(0, 128), (3, 96), (2, 96)]);
}

#[test]
fn failures_are_named() {
    let mut c = Fake::new(0, 0x1c);
    assert_eq!(
        bring_up(&mut c, &|_| None),
        Outcome::Failed("firmware file intel/ibt-0291-0291.sfi is missing".into())
    );
    let mut c = Fake::new(1, 0x1c);
    let (rsa_only, _) = image(false);
    assert!(
        matches!(bring_up(&mut c, &|_| Some(rsa_only.clone())), Outcome::Failed(e) if e.contains("ECDSA"))
    );
    let mut c = Fake::new(0, 0x1c);
    c.reject = true;
    assert!(
        matches!(bring_up(&mut c, &|_| Some(rsa_only.clone())), Outcome::Failed(e) if e.contains("rejected"))
    );
    let mut c = Fake::new(0, 0x1c);
    c.image = 3;
    assert_eq!(bring_up(&mut c, &|_| None), Outcome::Running);
    assert!(
        matches!(bring_up(&mut Fake::new(0, 0x1c), &|_| Some(vec![0; 700])), Outcome::Failed(e) if e.contains("RSA header"))
    );
}

/// A controller that does not know the vendor command.
struct Other;
impl Link for Other {
    fn send(&mut self, _p: &[u8]) -> bool {
        true
    }
    fn receive(&mut self, _t: Duration) -> Option<Vec<u8>> {
        Some(vec![hci::H4_EVT, 0x0e, 4, 1, 0x05, 0xfc, 0x01])
    }
}

#[test]
fn other_controllers_are_left_alone() {
    assert_eq!(
        bring_up(&mut Other, &|_| panic!("no file may be asked for")),
        Outcome::NotIntel
    );
}
