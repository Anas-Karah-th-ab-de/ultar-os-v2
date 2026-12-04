//! User-pointer bindings (`DRM_XE_VM_BIND_OP_MAP_USERPTR`).

use super::tests::{bind_arg, vm, Fake, Mem};
use super::*;

use alloc::vec;

const OP_USERPTR: u32 = 2;

fn fake_with_memory() -> Fake {
    Fake {
        user: vec![
            (0x40_0000, vec![0xa000, 0xb000, 0xc000], false),
            (0x80_0000, vec![0xf000_0000, 0xf000_1000], true),
        ],
        ..Fake::default()
    }
}

#[test]
fn program_memory_is_bound_by_address() {
    let (mut f, mut be) = (File::<Fake>::default(), fake_with_memory());
    let v = vm(&mut f, &mut be);
    let arg = bind_arg(v, 0, 0x40_1000, 0x2000, 0x1_0000, OP_USERPTR);
    f.vm_bind(&mut be, &arg, &mut Mem::default()).unwrap();
    assert_eq!(
        be.maps,
        vec![(be.vms + 100, 0x1_0000, vec![0xb000, 0xc000])]
    );
    assert_eq!(be.pats, vec![3]);
}

#[test]
fn cached_program_memory_needs_a_coherent_attribute() {
    let (mut f, mut be) = (File::<Fake>::default(), fake_with_memory());
    let v = vm(&mut f, &mut be);
    let mut arg = bind_arg(v, 0, 0x40_0000, 0x1000, 0x1_0000, OP_USERPTR);
    arg[24 + 12] = 2;
    assert_eq!(
        f.vm_bind(&mut be, &arg, &mut Mem::default()),
        Err(Errno::Inval)
    );
    assert!(be.maps.is_empty());
    // a framebuffer is not cached by the CPU: uncached is fine there
    let mut arg = bind_arg(v, 0, 0x80_0000, 0x2000, 0x2_0000, OP_USERPTR);
    arg[24 + 12] = 2;
    f.vm_bind(&mut be, &arg, &mut Mem::default()).unwrap();
    assert_eq!(be.pats, vec![2]);
}

#[test]
fn unknown_or_private_memory_and_bad_requests_are_refused() {
    let (mut f, mut be) = (File::<Fake>::default(), fake_with_memory());
    let v = vm(&mut f, &mut be);
    let none = Mem::default;
    // not shared memory of the program
    let arg = bind_arg(v, 0, 0x60_0000, 0x1000, 0x1_0000, OP_USERPTR);
    assert_eq!(f.vm_bind(&mut be, &arg, &mut none()), Err(Errno::Fault));
    // longer than the region
    let arg = bind_arg(v, 0, 0x40_0000, 0x4000, 0x1_0000, OP_USERPTR);
    assert_eq!(f.vm_bind(&mut be, &arg, &mut none()), Err(Errno::Fault));
    // not page aligned, a handle given, a null flag
    let arg = bind_arg(v, 0, 0x40_0800, 0x1000, 0x1_0000, OP_USERPTR);
    assert_eq!(f.vm_bind(&mut be, &arg, &mut none()), Err(Errno::Inval));
    let arg = bind_arg(v, 7, 0x40_0000, 0x1000, 0x1_0000, OP_USERPTR);
    assert_eq!(f.vm_bind(&mut be, &arg, &mut none()), Err(Errno::Inval));
    let mut arg = bind_arg(v, 0, 0x40_0000, 0x1000, 0x1_0000, OP_USERPTR);
    put32(&mut arg, 24 + 44, 1 << 2);
    assert_eq!(f.vm_bind(&mut be, &arg, &mut none()), Err(Errno::Inval));
    assert!(be.maps.is_empty());
}

#[test]
fn the_pin_lives_as_long_as_a_part_of_the_binding() {
    let (mut f, mut be) = (File::<Fake>::default(), fake_with_memory());
    be.user = vec![(0x40_0000, vec![0xa000, 0xb000, 0xc000], false)];
    let v = vm(&mut f, &mut be);
    let arg = bind_arg(v, 0, 0x40_0000, 0x3000, 0x1_0000, OP_USERPTR);
    f.vm_bind(&mut be, &arg, &mut Mem::default()).unwrap();
    let held = |f: &File<Fake>| {
        f.vms[&v]
            .binds
            .iter()
            .filter(|b| matches!(b.hold, Hold::User(_)))
            .count()
    };
    // unbinding the middle page splits the binding: two parts keep the memory
    let arg = bind_arg(v, 0, 0, 0x1000, 0x1_1000, 1);
    f.vm_bind(&mut be, &arg, &mut Mem::default()).unwrap();
    assert_eq!(held(&f), 2);
    let arg = bind_arg(v, 0, 0, 0x3000, 0x1_0000, 1);
    f.vm_bind(&mut be, &arg, &mut Mem::default()).unwrap();
    assert_eq!(held(&f), 0);
}
