use super::file::File;
use super::*;
use alloc::collections::BTreeMap;
use alloc::vec;

/// An NPU that finishes a job when the test says so.
#[derive(Default)]
struct Fake {
    next_va: u64,
    maps: BTreeMap<u64, (u64, bool, bool, Kind)>,
    opened: u32,
    closed: Vec<u32>,
    submitted: Vec<(u32, u64)>,
    done: Vec<(u32, u32)>,
    generation: u64,
    now: u64,
    alloc_fails: bool,
}

impl Engine<u32> for Fake {
    fn alloc(&mut self, pages: u64, _wc: bool) -> Option<(u32, Vec<u64>)> {
        (!self.alloc_fails).then(|| (7, (0..pages).map(|i| 0x10_0000 + i * 4096).collect()))
    }
    fn open(&mut self) -> Result<u32, Errno> {
        self.opened += 1;
        Ok(1 + self.opened)
    }
    fn close(&mut self, ssid: u32) {
        self.closed.push(ssid);
    }
    fn map(
        &mut self,
        _ssid: u32,
        kind: Kind,
        frames: &[u64],
        ro: bool,
        coherent: bool,
    ) -> Result<u64, Errno> {
        let va = 0xa000_0000 + self.next_va;
        self.next_va += frames.len() as u64 * 4096;
        self.maps
            .insert(va, (frames.len() as u64, ro, coherent, kind));
        Ok(va)
    }
    fn unmap(&mut self, _ssid: u32, _kind: Kind, va: u64, pages: u64) {
        assert_eq!(self.maps.remove(&va).map(|m| m.0), Some(pages));
    }
    fn submit(&mut self, ssid: u32, cmd: u64) -> Result<u32, Errno> {
        self.submitted.push((ssid, cmd));
        Ok(self.submitted.len() as u32)
    }
    fn done(&mut self, id: u32) -> Option<u32> {
        let i = self.done.iter().position(|d| d.0 == id)?;
        Some(self.done.remove(i).1)
    }
    fn generation(&mut self) -> u64 {
        self.generation
    }
    fn reset(&mut self) {
        self.generation += 1;
    }
    fn heartbeat(&mut self) -> Result<u64, Errno> {
        Ok(42)
    }
    fn now_ns(&mut self) -> u64 {
        self.now
    }
    fn unique_id(&mut self) -> u64 {
        99
    }
}

/// The program's memory: the handle list of a submit at address 0x1000.
struct Prog(Vec<u8>, Vec<(u64, Vec<u8>)>);

impl User for Prog {
    fn write(&mut self, addr: u64, data: &[u8]) -> bool {
        self.1.push((addr, data.to_vec()));
        true
    }
    fn read(&mut self, addr: u64, len: usize) -> Option<Vec<u8>> {
        (addr == 0x1000 && len <= self.0.len()).then(|| self.0[..len].to_vec())
    }
}

fn prog(handles: &[u32]) -> Prog {
    Prog(
        handles.iter().flat_map(|h| h.to_le_bytes()).collect(),
        Vec::new(),
    )
}

const fn iowr(nr_: u32, size: u32) -> u32 {
    3 << 30 | size << 16 | (b'd' as u32) << 8 | (DRM_COMMAND_BASE + nr_)
}

fn facts() -> Facts {
    Facts {
        device_id: 0x7d1d,
        revision: 4,
        clock_hz: 1,
        tile_config: 0,
        sku: 0x3630,
        fw_api: vec![0, 0, 0, 0x3_0001],
        user_base: 0xa000_0000,
        dma_range: true,
    }
}

struct Rig {
    file: File<u32>,
    eng: Fake,
    facts: Facts,
}

impl Rig {
    fn new() -> Rig {
        Rig {
            file: File::default(),
            eng: Fake::default(),
            facts: facts(),
        }
    }

    fn call(&mut self, req: u32, arg: &mut [u8], user: &mut Prog) -> Result<(), Errno> {
        ioctl(&self.facts, &mut self.file, &mut self.eng, req, arg, user)
    }

    /// Creates a buffer; (handle, NPU address).
    fn create(&mut self, size: u64, flags: u32) -> (u32, u64) {
        let mut a = [0u8; 24];
        put64(&mut a, 0, size);
        put32(&mut a, 8, flags);
        self.call(iowr(nr::BO_CREATE, 24), &mut a, &mut prog(&[]))
            .unwrap();
        (u32_at(&a, 12), u64_at(&a, 16))
    }

    fn submit(&mut self, handles: &[u32], offset: u32) -> Result<(), Errno> {
        let mut a = [0u8; 32];
        put64(&mut a, 0, 0x1000);
        put32(&mut a, 8, handles.len() as u32);
        put32(&mut a, 20, offset);
        self.call(iowr(nr::SUBMIT, 32), &mut a, &mut prog(handles))
    }

    fn wait(&mut self, handle: u32, limit: i64) -> Result<u32, Errno> {
        let mut a = [0u8; 24];
        put32(&mut a, 0, handle);
        put64(&mut a, 8, limit as u64);
        self.call(iowr(nr::BO_WAIT, 24), &mut a, &mut prog(&[]))
            .map(|_| u32_at(&a, 16))
    }

    fn close_bo(&mut self, handle: u32) -> Result<(), Errno> {
        let mut a = [0u8; 8];
        put32(&mut a, 0, handle);
        self.call(
            1 << 30 | 8 << 16 | (b'd' as u32) << 8 | DRM_GEM_CLOSE,
            &mut a,
            &mut prog(&[]),
        )
    }
}

#[test]
fn request_numbers_as_linux_has_them() {
    // DRM_IOCTL_IVPU_GET_PARAM = _IOWR('d', 0x40, 16 bytes), DRM_IOCTL_VERSION = _IOWR('d', 0, 64)
    assert_eq!(iowr(nr::GET_PARAM, 16), 0xc010_6440);
    let r = Request::decode(0xc040_6400).unwrap();
    assert_eq!((r.nr, r.size, r.read, r.write), (0, 64, true, true));
    assert_eq!(Request::decode(0x5401), None);
}

#[test]
fn version_names_the_driver() {
    let mut r = Rig::new();
    let mut a = [0u8; 64];
    put64(&mut a, 16, 4); // room for four bytes of the name
    put64(&mut a, 24, 0x5000);
    let mut p = prog(&[]);
    r.call(0xc040_6400, &mut a, &mut p).unwrap();
    assert_eq!(u32_at(&a, 0), 1);
    assert_eq!(u64_at(&a, 16), 9);
    assert_eq!(p.1, vec![(0x5000, b"inte".to_vec())]);
}

#[test]
fn parameters() {
    let mut r = Rig::new();
    let mut get = |p: u32, index: u32| {
        let mut a = [0u8; 16];
        put32(&mut a, 0, p);
        put32(&mut a, 4, index);
        r.call(iowr(nr::GET_PARAM, 16), &mut a, &mut prog(&[]))
            .map(|_| u64_at(&a, 8))
    };
    assert_eq!(get(param::DEVICE_ID, 0), Ok(0x7d1d));
    assert_eq!(get(param::NUM_CONTEXTS, 0), Ok(62));
    assert_eq!(get(param::CONTEXT_BASE_ADDRESS, 0), Ok(0xa000_0000));
    assert_eq!(get(param::FW_API_VERSION, 3), Ok(0x3_0001));
    assert_eq!(get(param::FW_API_VERSION, 9), Err(Errno::Inval));
    assert_eq!(get(param::ENGINE_HEARTBEAT, 0), Ok(42));
    assert_eq!(get(param::CAPABILITIES, CAP_DMA_MEMORY_RANGE), Ok(1));
    assert_eq!(get(param::CAPABILITIES, 3), Ok(0));
    assert_eq!(get(param::CONTEXT_ID, 0), Ok(2));
    assert_eq!(get(param::CONTEXT_ID, 0), Ok(2));
    assert_eq!(get(77, 0), Err(Errno::Inval));
}

#[test]
fn buffers_get_addresses_and_go_again() {
    let mut r = Rig::new();
    let (h1, va1) = r.create(5000, bo::MAPPABLE);
    let (h2, va2) = r.create(4096, bo::DMA_MEM | bo::READ_ONLY | bo::WC);
    assert_eq!((h1, va1, h2, va2), (1, 0xa000_0000, 2, 0xa000_2000));
    assert_eq!(r.eng.maps[&va1], (2, false, true, Kind::User));
    assert_eq!(r.eng.maps[&va2], (1, true, true, Kind::Dma));
    let mut a = [0u8; 32];
    put32(&mut a, 0, h1);
    r.call(iowr(nr::BO_INFO, 32), &mut a, &mut prog(&[]))
        .unwrap();
    assert_eq!(
        (u32_at(&a, 4), u64_at(&a, 8), u64_at(&a, 16), u64_at(&a, 24)),
        (bo::MAPPABLE, va1, 1 << 32, 8192)
    );
    assert_eq!(r.file.buffer_at(1 << 32), Some((&7, 8192)));
    assert_eq!(r.file.buffer_at(2 << 32), None); // not mappable
    assert_eq!(r.file.buffer_at((1 << 32) + 4096), None);
    r.close_bo(h1).unwrap();
    assert_eq!(r.close_bo(h1), Err(Errno::Inval));
    assert!(!r.eng.maps.contains_key(&va1) && r.eng.maps.contains_key(&va2));
    assert_eq!(r.file.buffer_at(1 << 32), None);
}

#[test]
fn refuses_bad_buffers() {
    let mut r = Rig::new();
    fn bad(r: &mut Rig, size: u64, flags: u32) -> Result<(), Errno> {
        let mut a = [0u8; 24];
        put64(&mut a, 0, size);
        put32(&mut a, 8, flags);
        r.call(iowr(nr::BO_CREATE, 24), &mut a, &mut prog(&[]))
    }
    assert_eq!(bad(&mut r, 0, 0), Err(Errno::Inval));
    assert_eq!(bad(&mut r, 4096, 0x40), Err(Errno::Inval));
    assert_eq!(bad(&mut r, 4096, 0x1_0000), Err(Errno::Inval)); // uncached is not offered
    r.eng.alloc_fails = true;
    assert_eq!(bad(&mut r, 4096, 0), Err(Errno::NoMem));
    let mut short = [0u8; 8];
    assert_eq!(
        r.call(iowr(nr::BO_CREATE, 8), &mut short, &mut prog(&[])),
        Err(Errno::Inval)
    );
    assert_eq!(
        r.call(iowr(0x33, 8), &mut short, &mut prog(&[])),
        Err(Errno::Inval)
    );
    assert_eq!(
        r.call(0x5401, &mut short, &mut prog(&[])),
        Err(Errno::NoTty)
    );
}

#[test]
fn job_runs_and_wait_reports_its_status() {
    let mut r = Rig::new();
    let (cmd, va) = r.create(8192, bo::MAPPABLE);
    let (data, _) = r.create(4096, bo::MAPPABLE);
    assert_eq!(r.submit(&[cmd, data], 4), Err(Errno::Inval)); // offset not 8-aligned
    assert_eq!(r.submit(&[cmd, data], 8192), Err(Errno::Inval));
    assert_eq!(r.submit(&[cmd, 9], 0), Err(Errno::NoEnt));
    assert_eq!(r.submit(&[], 0), Err(Errno::Inval));
    r.submit(&[cmd, data], 64).unwrap();
    assert_eq!(r.eng.submitted, vec![(2, va + 64)]);
    assert_eq!(r.submit(&[cmd], 0), Err(Errno::Busy));
    r.eng.now = 1000;
    assert_eq!(r.wait(cmd, 5000), Err(Errno::Again));
    assert_eq!(r.wait(cmd, 1000), Err(Errno::Time));
    assert_eq!(r.wait(cmd, 0), Err(Errno::Time));
    assert_eq!(r.wait(data, 0), Ok(0)); // not a running command buffer
    r.eng.done.push((1, 3));
    assert_eq!(r.wait(cmd, 5000), Ok(3));
    assert_eq!(r.file.pending(), 0);
    r.submit(&[cmd], 0).unwrap();
}

#[test]
fn closed_buffer_lives_until_its_job_is_done() {
    let mut r = Rig::new();
    let (cmd, _) = r.create(4096, 0);
    let (data, dva) = r.create(4096, 0);
    r.submit(&[cmd, data], 0).unwrap();
    r.close_bo(data).unwrap();
    assert!(r.eng.maps.contains_key(&dva));
    assert_eq!(r.submit(&[cmd, data], 0), Err(Errno::NoEnt));
    r.eng.done.push((1, 0));
    assert_eq!(r.wait(cmd, 0), Ok(0));
    assert!(!r.eng.maps.contains_key(&dva));
    assert_eq!(r.file.buffers(), 1);
}

#[test]
fn reset_and_hang_abort_jobs() {
    let mut r = Rig::new();
    let (cmd, _) = r.create(4096, 0);
    r.submit(&[cmd], 0).unwrap();
    r.eng.generation += 1; // the NPU was reset under the job
    assert_eq!(r.wait(cmd, 0), Ok(JOB_ABORTED));
    r.submit(&[cmd], 0).unwrap();
    r.eng.now = JOB_TIMEOUT_NS + 1; // nothing came back: the file asks for the reset itself
    assert_eq!(r.wait(cmd, 0), Ok(JOB_ABORTED));
    assert_eq!(r.eng.generation, 2);
}

#[test]
fn close_ends_the_context() {
    let mut r = Rig::new();
    let (cmd, _) = r.create(4096, 0);
    r.submit(&[cmd], 0).unwrap();
    r.file.close(&mut r.eng);
    assert_eq!(r.eng.closed, vec![2]);
    assert_eq!((r.file.pending(), r.file.buffers()), (0, 0));
    r.file.close(&mut r.eng); // twice: nothing more
    assert_eq!(r.eng.closed, vec![2]);
}
