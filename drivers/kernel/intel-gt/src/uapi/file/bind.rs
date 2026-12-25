//! Binding memory into an address space (`DRM_IOCTL_XE_VM_BIND`): buffers, ranges that map to
//! nothing ("null", `DRM_XE_VM_BIND_FLAG_NULL`), removing, and replacing what a new binding
//! covers – a binding that is only partly covered keeps its other parts, as Linux splits it.

use super::*;

/// `DRM_XE_VM_BIND_FLAG_NULL`: the range maps to nothing.
const BIND_FLAG_NULL: u32 = 1 << 2;
/// `DRM_XE_VM_BIND_OP_MAP_USERPTR`: memory of the program by its address (in `obj_offset`).
const OP_MAP_USERPTR: u32 = 2;

impl<B: Backend> File<B> {
    /// One bind operation (80 bytes of `struct drm_xe_vm_bind_op`).
    fn bind_op(&mut self, be: &mut B, vm_id: u32, op: &[u8]) -> Result<(), Errno> {
        let b = fields(op, 80, 52, true)?;
        let (handle, pat, offset) = (u32_at(b, 8), u16_at(b, 12), u64_at(b, 16));
        let (range, addr, kind, flags) =
            (u64_at(b, 24), u64_at(b, 32), u32_at(b, 40), u32_at(b, 44));
        // flags: read-only, immediate and dumpable change nothing here; null maps to nothing;
        // the others are not there
        if u16_at(b, 14) != 0 || flags & !0b1111 != 0 || pat > 4 {
            return Err(Errno::Inval);
        }
        let null = flags & BIND_FLAG_NULL != 0;
        match kind {
            0 if null => self.bind_null(be, vm_id, addr, range, handle, offset),
            0 => self.bind_buffer(be, vm_id, handle, (offset, range, addr), pat as u8),
            OP_MAP_USERPTR if !null && handle == 0 => {
                self.bind_user(be, vm_id, (offset, range, addr), pat as u8)
            }
            1 => {
                if (range | addr) % PAGE != 0 || range == 0 || handle != 0 || null {
                    return Err(Errno::Inval);
                }
                self.unbind(be, vm_id, addr, range)
            }
            3 if !null => {
                let vm = self.vms.get(&vm_id).ok_or(Errno::NoEnt)?;
                let ranges: Vec<(u64, u64)> = vm
                    .binds
                    .iter()
                    .filter(|x| x.handle == handle)
                    .map(|x| (x.va, x.pages * PAGE))
                    .collect();
                ranges
                    .into_iter()
                    .try_for_each(|(va, len)| self.unbind(be, vm_id, va, len))
            }
            _ => Err(Errno::Inval),
        }
    }

    /// Maps `[addr, addr + range)` to nothing.
    fn bind_null(
        &mut self,
        be: &mut B,
        vm_id: u32,
        addr: u64,
        range: u64,
        handle: u32,
        offset: u64,
    ) -> Result<(), Errno> {
        let aligned = (range | addr).is_multiple_of(PAGE) && range != 0;
        let fits = addr.checked_add(range).is_some_and(|e| e <= VA_END);
        if !aligned || !fits || handle != 0 || offset != 0 {
            return Err(Errno::Inval);
        }
        self.unbind(be, vm_id, addr, range)?;
        let vm = self.vms.get_mut(&vm_id).ok_or(Errno::NoEnt)?;
        if vm.binds.len() >= MAX_BINDS {
            return Err(Errno::NoMem);
        }
        be.vm_map_null(vm.backend, addr, range / PAGE)?;
        vm.binds.push(Bind {
            va: addr,
            pages: range / PAGE,
            handle: 0,
            hold: Hold::Nothing,
        });
        Ok(())
    }

    /// Maps `range` bytes of buffer `handle` from `offset` at `addr`.
    fn bind_buffer(
        &mut self,
        be: &mut B,
        vm_id: u32,
        handle: u32,
        (offset, range, addr): (u64, u64, u64),
        pat: u8,
    ) -> Result<(), Errno> {
        let (buffer, size, owner, wc) = self.buffers.get(&handle).ok_or(Errno::NoEnt)?;
        // memory the CPU caches must be seen coherently by the GT (as Linux requires)
        if !*wc && !PAT_COHERENT.contains(&pat) {
            return Err(Errno::Inval);
        }
        let aligned = (range | addr | offset) % PAGE == 0 && range != 0;
        let fits = offset.checked_add(range).is_some_and(|e| e <= *size)
            && addr.checked_add(range).is_some_and(|e| e <= VA_END);
        if !aligned || !fits || (*owner != 0 && *owner != vm_id) {
            return Err(Errno::Inval);
        }
        let buffer = buffer.clone();
        let first = (offset / PAGE) as usize;
        let all = be.buffer_pages(&buffer);
        let pages = all
            .get(first..first + (range / PAGE) as usize)
            .ok_or(Errno::Inval)?;
        self.unbind(be, vm_id, addr, range)?;
        let vm = self.vms.get_mut(&vm_id).ok_or(Errno::NoEnt)?;
        if vm.binds.len() >= MAX_BINDS {
            return Err(Errno::NoMem);
        }
        be.vm_map(vm.backend, addr, pages, pat)?;
        vm.binds.push(Bind {
            va: addr,
            pages: range / PAGE,
            handle,
            hold: Hold::Buffer(buffer),
        });
        Ok(())
    }

    /// Maps `range` bytes of the program's memory at `user` to `addr`.
    fn bind_user(
        &mut self,
        be: &mut B,
        vm_id: u32,
        (user, range, addr): (u64, u64, u64),
        pat: u8,
    ) -> Result<(), Errno> {
        let aligned = (range | addr | user) % PAGE == 0 && range != 0;
        let fits = user.checked_add(range).is_some()
            && addr.checked_add(range).is_some_and(|e| e <= VA_END);
        if !aligned || !fits || !self.vms.contains_key(&vm_id) {
            return Err(Errno::Inval);
        }
        let got = be.user_pages(user, range)?;
        if got.pages.len() as u64 != range / PAGE {
            return Err(Errno::Fault);
        }
        // memory the CPU caches must be seen coherently by the GT (as for buffers)
        if !got.uncached && !PAT_COHERENT.contains(&pat) {
            return Err(Errno::Inval);
        }
        self.unbind(be, vm_id, addr, range)?;
        let vm = self.vms.get_mut(&vm_id).ok_or(Errno::NoEnt)?;
        if vm.binds.len() >= MAX_BINDS {
            return Err(Errno::NoMem);
        }
        be.vm_map(vm.backend, addr, &got.pages, pat)?;
        vm.binds.push(Bind {
            va: addr,
            pages: range / PAGE,
            handle: 0,
            hold: Hold::User(got.pin),
        });
        Ok(())
    }

    /// Removes what is bound inside `[addr, addr + range)`. A binding that only partly lies
    /// inside keeps its parts outside (as Linux splits a mapping).
    fn unbind(&mut self, be: &mut B, vm_id: u32, addr: u64, range: u64) -> Result<(), Errno> {
        let vm = self.vms.get_mut(&vm_id).ok_or(Errno::NoEnt)?;
        let end = addr + range;
        let touches = |x: &Bind<B>| x.va < end && x.va + x.pages * PAGE > addr;
        if vm.binds.len() + 2 * vm.binds.iter().filter(|x| touches(x)).count() > MAX_BINDS + 2 {
            return Err(Errno::NoMem);
        }
        let (hit, mut keep): (Vec<_>, Vec<_>) = core::mem::take(&mut vm.binds)
            .into_iter()
            .partition(touches);
        let mut result = Ok(());
        for x in hit {
            let (from, to) = (x.va.max(addr), (x.va + x.pages * PAGE).min(end));
            if result.is_ok() {
                result = be.vm_unmap(vm.backend, from, (to - from) / PAGE);
            }
            if result.is_err() {
                keep.push(x);
                continue;
            }
            let part = |va: u64, stop: u64| Bind {
                va,
                pages: (stop - va) / PAGE,
                handle: x.handle,
                hold: x.hold.clone(),
            };
            if x.va < from {
                keep.push(part(x.va, from));
            }
            if to < x.va + x.pages * PAGE {
                keep.push(part(to, x.va + x.pages * PAGE));
            }
        }
        vm.binds = keep;
        result
    }

    /// `DRM_IOCTL_XE_VM_BIND`. The operations take effect before this returns, so the fences
    /// are stored right away.
    pub fn vm_bind(&mut self, be: &mut B, arg: &[u8], user: &mut impl User) -> Result<(), Errno> {
        let b = fields(arg, 136, 120, true)?;
        let (vm_id, queue, count) = (u32_at(b, 8), u32_at(b, 12), u32_at(b, 20));
        if u32_at(b, 16) != 0 || u32_at(b, 104) != 0 {
            return Err(Errno::Inval);
        }
        // a bind queue of this address space may be named; binds take effect at once anyway
        let named = |q: &Queue| q.backend.is_none() && q.vm == vm_id;
        if queue != 0 && !self.queues.get(&queue).is_some_and(named) {
            return Err(Errno::Inval);
        }
        // no operation at all: only the syncs, stored when the binds before are done – they are
        if count > MAX_BIND_OPS {
            return Err(Errno::Inval);
        }
        if !self.vms.contains_key(&vm_id) {
            return Err(Errno::NoEnt);
        }
        let syncs = sync::read(user, u64_at(b, 112), u32_at(b, 108))?;
        self.syncs_ready(be, &syncs)?;
        if count == 1 {
            self.bind_op(be, vm_id, &b[24..104])?;
        } else if count > 1 {
            let vector = u64_at(b, 24);
            for i in 0..count as u64 {
                let op = user.read(vector + i * 80, 80).ok_or(Errno::Fault)?;
                self.bind_op(be, vm_id, &op)?;
            }
        }
        self.finish_now(&syncs, user)
    }
}
