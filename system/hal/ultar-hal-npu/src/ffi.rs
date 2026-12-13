//! Rohe Level-Zero-Schnittstelle: Strukturen und Funktionszeiger nach `ze_api.h` und `ze_graph_ext.h`
//! (oneAPI Level Zero, Intel level-zero-npu-extensions; MIT). Nur die Teile, die `Npu`/`Net` brauchen.

use std::ffi::{c_char, c_void};

pub type ZeResult = u32;
pub type Handle = *mut c_void;

/// Typ eines Level-Zero-Funktionszeigers mit den Argumenttypen `$a` (Ergebnis immer `ZeResult`)
macro_rules! zfn {
    ($($a:ty),*) => {
        // SAFETY: nur ein Typ; aufgerufen wird ausschliesslich in `unsafe`-Bloecken mit eigener Begruendung
        unsafe extern "C" fn($($a),*) -> ZeResult
    };
}

/// Strukturtypen (Kern und Graph-Erweiterung)
pub const ST_CONTEXT_DESC: u32 = 0xd;
pub const ST_COMMAND_QUEUE_DESC: u32 = 0xe;
pub const ST_COMMAND_LIST_DESC: u32 = 0xf;
pub const ST_HOST_MEM_ALLOC_DESC: u32 = 0x16;
pub const ST_GRAPH_DESC: u32 = 0x2;
pub const ST_GRAPH_PROPERTIES: u32 = 0x3;
pub const ST_GRAPH_ARGUMENT_PROPERTIES: u32 = 0x4;
/// Graph-Format: vorab uebersetzt (ELF)
pub const GRAPH_FORMAT_NATIVE: u32 = 0x1;
/// Befehlswarteschlange synchron
pub const QUEUE_MODE_SYNCHRONOUS: u32 = 1;
/// Name der Graph-Erweiterung, deren Tabelle (Version 1.2) genutzt wird
pub const GRAPH_EXT_1_2: &[u8] = b"ZE_extension_graph_1_2\0";

/// Beschreibung mit Kennzeichen (Kontext, Host-Speicher)
#[repr(C)]
pub struct Desc {
    pub stype: u32,
    pub next: *const c_void,
    pub flags: u32,
}

#[repr(C)]
pub struct QueueDesc {
    pub stype: u32,
    pub next: *const c_void,
    pub ordinal: u32,
    pub index: u32,
    pub flags: u32,
    pub mode: u32,
    pub priority: u32,
}

#[repr(C)]
pub struct ListDesc {
    pub stype: u32,
    pub next: *const c_void,
    pub ordinal: u32,
    pub flags: u32,
}

#[repr(C)]
pub struct GraphDesc {
    pub stype: u32,
    pub next: *const c_void,
    pub format: u32,
    pub size: usize,
    pub input: *const u8,
    pub flags: *const c_char,
}

#[repr(C)]
pub struct GraphProps {
    pub stype: u32,
    pub next: *mut c_void,
    pub nargs: u32,
}

#[repr(C)]
pub struct ArgProps {
    pub stype: u32,
    pub next: *mut c_void,
    pub name: [c_char; 256],
    pub kind: u32,
    pub dims: [u32; 5],
    pub net_prec: u32,
    pub net_layout: u32,
    pub dev_prec: u32,
    pub dev_layout: u32,
}

/// Tabelle der Graph-Erweiterung, Version 1.0 (die ersten sieben Eintraege genuegen)
#[repr(C)]
pub struct GraphDdi {
    pub create: zfn!(Handle, Handle, *const GraphDesc, *mut Handle),
    pub destroy: zfn!(Handle),
    pub props: zfn!(Handle, *mut GraphProps),
    pub arg_props: zfn!(Handle, u32, *mut ArgProps),
    pub set_arg: zfn!(Handle, u32, *const c_void),
    pub append_init: zfn!(Handle, Handle, Handle, u32, *mut Handle),
    pub append_exec: zfn!(Handle, Handle, Handle, Handle, u32, *mut Handle),
}

/// Kernfunktionen des Laders
pub struct Fns {
    pub init: zfn!(u32),
    pub driver_get: zfn!(*mut u32, *mut Handle),
    pub device_get: zfn!(Handle, *mut u32, *mut Handle),
    pub context_create: zfn!(Handle, *const Desc, *mut Handle),
    pub context_destroy: zfn!(Handle),
    pub mem_alloc_host: zfn!(Handle, *const Desc, usize, usize, *mut *mut c_void),
    pub mem_free: zfn!(Handle, *mut c_void),
    pub ext_fn: zfn!(Handle, *const c_char, *mut *mut c_void),
    pub queue_create: zfn!(Handle, Handle, *const QueueDesc, *mut Handle),
    pub queue_destroy: zfn!(Handle),
    pub queue_exec: zfn!(Handle, u32, *mut Handle, Handle),
    pub queue_sync: zfn!(Handle, u64),
    pub list_create: zfn!(Handle, Handle, *const ListDesc, *mut Handle),
    pub list_destroy: zfn!(Handle),
    pub list_close: zfn!(Handle),
}

impl Fns {
    /// Alle Kernfunktionen aus dem geladenen Lader holen
    pub fn load(lib: &libloading::Library) -> Result<Fns, libloading::Error> {
        // SAFETY: Die Signaturen folgen ze_api.h; die Zeiger bleiben gueltig, solange `lib` lebt
        // (`Npu` haelt die Bibliothek bis zu ihrem Ende, alle Nutzer leihen sich `Npu`).
        unsafe {
            Ok(Fns {
                init: *lib.get(b"zeInit\0")?,
                driver_get: *lib.get(b"zeDriverGet\0")?,
                device_get: *lib.get(b"zeDeviceGet\0")?,
                context_create: *lib.get(b"zeContextCreate\0")?,
                context_destroy: *lib.get(b"zeContextDestroy\0")?,
                mem_alloc_host: *lib.get(b"zeMemAllocHost\0")?,
                mem_free: *lib.get(b"zeMemFree\0")?,
                ext_fn: *lib.get(b"zeDriverGetExtensionFunctionAddress\0")?,
                queue_create: *lib.get(b"zeCommandQueueCreate\0")?,
                queue_destroy: *lib.get(b"zeCommandQueueDestroy\0")?,
                queue_exec: *lib.get(b"zeCommandQueueExecuteCommandLists\0")?,
                queue_sync: *lib.get(b"zeCommandQueueSynchronize\0")?,
                list_create: *lib.get(b"zeCommandListCreate\0")?,
                list_destroy: *lib.get(b"zeCommandListDestroy\0")?,
                list_close: *lib.get(b"zeCommandListClose\0")?,
            })
        }
    }
}
