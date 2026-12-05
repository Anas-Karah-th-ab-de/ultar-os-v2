//! GGUF-Leser (Version 2/3) ohne Kopie: Die Datei wird eingeblendet (mmap), Tensoren sind Ausschnitte daraus.
//!
//! Konvention wie ggml: `dims[0]` ist die zusammenhaengende Dimension (Eingang einer Gewichtsmatrix),
//! `dims[1]` die Ausgaenge, `dims[2]` bei Experten-Tensoren die Expertennummer.

use std::collections::HashMap;
use std::fs::File;
use std::path::Path;

use memmap2::Mmap;

use crate::quant::GgmlType;

#[derive(Debug, Clone)]
pub enum Value {
    U8(u8),
    I8(i8),
    U16(u16),
    I16(i16),
    U32(u32),
    I32(i32),
    F32(f32),
    Bool(bool),
    Str(String),
    U64(u64),
    I64(i64),
    F64(f64),
    Arr(Vec<Value>),
}

impl Value {
    pub fn as_u64(&self) -> Option<u64> {
        Some(match *self {
            Value::U8(v) => v as u64,
            Value::U16(v) => v as u64,
            Value::U32(v) => v as u64,
            Value::U64(v) => v,
            Value::I8(v) if v >= 0 => v as u64,
            Value::I16(v) if v >= 0 => v as u64,
            Value::I32(v) if v >= 0 => v as u64,
            Value::I64(v) if v >= 0 => v as u64,
            Value::Bool(b) => b as u64,
            _ => return None,
        })
    }
    pub fn as_f32(&self) -> Option<f32> {
        Some(match *self {
            Value::F32(v) => v,
            Value::F64(v) => v as f32,
            _ => return self.as_u64().map(|v| v as f32),
        })
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_arr(&self) -> Option<&[Value]> {
        match self {
            Value::Arr(a) => Some(a),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct TensorInfo {
    pub name: String,
    pub dims: Vec<u64>,
    pub ty: GgmlType,
    /// Absoluter Byte-Offset in der Datei
    pub offset: usize,
    pub n_bytes: usize,
}

impl TensorInfo {
    pub fn n_elements(&self) -> u64 {
        self.dims.iter().product()
    }
    /// Bytes einer Zeile (dims[0] Elemente)
    pub fn row_bytes(&self) -> usize {
        self.ty.row_bytes(self.dims[0] as usize)
    }
}

pub struct Gguf {
    pub map: Mmap,
    pub meta: HashMap<String, Value>,
    pub tensors: Vec<TensorInfo>,
    index: HashMap<String, usize>,
    pub alignment: usize,
    pub data_offset: usize,
}

#[derive(Debug)]
pub struct GgufError(pub String);
impl std::fmt::Display for GgufError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "gguf: {}", self.0)
    }
}
impl std::error::Error for GgufError {}

fn err<T>(m: impl Into<String>) -> Result<T, GgufError> {
    Err(GgufError(m.into()))
}

struct Rd<'a> {
    b: &'a [u8],
    p: usize,
}

impl<'a> Rd<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], GgufError> {
        if self.p + n > self.b.len() {
            return err("Datei zu kurz");
        }
        let s = &self.b[self.p..self.p + n];
        self.p += n;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, GgufError> {
        Ok(self.take(1)?[0])
    }
    /// The next `N` bytes as an array.
    fn array<const N: usize>(&mut self) -> Result<[u8; N], GgufError> {
        let mut a = [0u8; N];
        a.copy_from_slice(self.take(N)?);
        Ok(a)
    }
    fn u16(&mut self) -> Result<u16, GgufError> {
        Ok(u16::from_le_bytes(self.array()?))
    }
    fn u32(&mut self) -> Result<u32, GgufError> {
        Ok(u32::from_le_bytes(self.array()?))
    }
    fn u64(&mut self) -> Result<u64, GgufError> {
        Ok(u64::from_le_bytes(self.array()?))
    }
    fn string(&mut self) -> Result<String, GgufError> {
        let n = self.u64()? as usize;
        let s = self.take(n)?;
        Ok(String::from_utf8_lossy(s).into_owned())
    }
    fn value(&mut self, ty: u32) -> Result<Value, GgufError> {
        Ok(match ty {
            0 => Value::U8(self.u8()?),
            1 => Value::I8(self.u8()? as i8),
            2 => Value::U16(self.u16()?),
            3 => Value::I16(self.u16()? as i16),
            4 => Value::U32(self.u32()?),
            5 => Value::I32(self.u32()? as i32),
            6 => Value::F32(f32::from_bits(self.u32()?)),
            7 => Value::Bool(self.u8()? != 0),
            8 => Value::Str(self.string()?),
            9 => {
                let et = self.u32()?;
                let n = self.u64()? as usize;
                let mut v = Vec::with_capacity(n.min(1 << 20));
                for _ in 0..n {
                    v.push(self.value(et)?);
                }
                Value::Arr(v)
            }
            10 => Value::U64(self.u64()?),
            11 => Value::I64(self.u64()? as i64),
            12 => Value::F64(f64::from_bits(self.u64()?)),
            t => return err(format!("unbekannter Werttyp {t}")),
        })
    }
}

impl Gguf {
    pub fn open(path: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        let f = File::open(path)?;
        // SAFETY: Datei wird nur gelesen; Aenderungen von aussen waehrend des Laufs sind nicht vorgesehen.
        let map = unsafe { Mmap::map(&f)? };
        let (meta, tensors, alignment, data_offset) = Self::parse(&map)?;
        let index = tensors
            .iter()
            .enumerate()
            .map(|(i, t)| (t.name.clone(), i))
            .collect();
        Ok(Gguf {
            map,
            meta,
            tensors,
            index,
            alignment,
            data_offset,
        })
    }

    #[allow(clippy::type_complexity)]
    fn parse(
        b: &[u8],
    ) -> Result<(HashMap<String, Value>, Vec<TensorInfo>, usize, usize), GgufError> {
        let mut r = Rd { b, p: 0 };
        if r.take(4)? != b"GGUF" {
            return err("kein GGUF");
        }
        let ver = r.u32()?;
        if !(2..=3).contains(&ver) {
            return err(format!("GGUF-Version {ver} nicht unterstuetzt"));
        }
        let n_t = r.u64()? as usize;
        let n_kv = r.u64()? as usize;
        let mut meta = HashMap::new();
        for _ in 0..n_kv {
            let k = r.string()?;
            let ty = r.u32()?;
            let v = r.value(ty)?;
            meta.insert(k, v);
        }
        let alignment = meta
            .get("general.alignment")
            .and_then(|v| v.as_u64())
            .unwrap_or(32) as usize;
        let mut raw = Vec::with_capacity(n_t);
        for _ in 0..n_t {
            let name = r.string()?;
            let nd = r.u32()? as usize;
            let mut dims = Vec::with_capacity(nd);
            for _ in 0..nd {
                dims.push(r.u64()?);
            }
            let ty = GgmlType::from_u32(r.u32()?)
                .ok_or_else(|| GgufError(format!("Tensortyp von {name} unbekannt")))?;
            let off = r.u64()? as usize;
            raw.push((name, dims, ty, off));
        }
        let data_offset = r.p.div_ceil(alignment) * alignment;
        let mut tensors = Vec::with_capacity(n_t);
        for (name, dims, ty, off) in raw {
            let ne: u64 = dims.iter().product();
            let n_bytes = ty.row_bytes(dims[0] as usize) * (ne / dims[0]) as usize;
            let offset = data_offset + off;
            if offset + n_bytes > b.len() {
                return err(format!("Tensor {name} reicht ueber das Dateiende"));
            }
            tensors.push(TensorInfo {
                name,
                dims,
                ty,
                offset,
                n_bytes,
            });
        }
        Ok((meta, tensors, alignment, data_offset))
    }

    pub fn tensor(&self, name: &str) -> Option<&TensorInfo> {
        self.index.get(name).map(|&i| &self.tensors[i])
    }
    pub fn data(&self, t: &TensorInfo) -> &[u8] {
        &self.map[t.offset..t.offset + t.n_bytes]
    }
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.meta.get(key)
    }
    pub fn arch(&self) -> &str {
        self.get("general.architecture")
            .and_then(|v| v.as_str())
            .unwrap_or("")
    }
    /// Wert `<arch>.<key>`
    pub fn arch_u64(&self, key: &str) -> Option<u64> {
        self.get(&format!("{}.{}", self.arch(), key))
            .and_then(|v| v.as_u64())
    }
    pub fn arch_f32(&self, key: &str) -> Option<f32> {
        self.get(&format!("{}.{}", self.arch(), key))
            .and_then(|v| v.as_f32())
    }
}
