//! Who a process belongs to: an app of the launcher, a service of the service manager, or
//! the system. The launcher and the service manager name their own processes (an app's
//! first process, a service's main process); every other process belongs to the nearest of
//! those among its ancestors, else to the app or service whose own user it runs as.

use crate::procfs::Raw;
use std::collections::BTreeMap;
use ultar_bus::messages::launcher::Role;
use ultar_bus::messages::tasks::Owner;

/// How far up the parent chain is followed (a loop in a faulty table ends here).
const MAX_DEPTH: usize = 64;

/// An app as the launcher knows it: id, own user and its running programs `(role, pid)`.
pub type AppPids = (String, u32, Vec<(Role, u32)>);

/// The processes the launcher and the service manager know.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Known {
    /// Main process id → owner and, for an app, which of its programs.
    pub main: BTreeMap<u32, (Owner, Option<Role>)>,
    /// User id → owner (an app's own user; a service's user when only one service has it).
    pub users: BTreeMap<u32, Owner>,
}

impl Known {
    /// From the launcher's apps `(id, uid, [(role, pid)])` and the service manager's services
    /// `(name, pid, uid)`.
    pub fn new(apps: &[AppPids], services: &[(String, u32, u32)]) -> Known {
        let mut known = Known::default();
        let mut service_users: BTreeMap<u32, Vec<&str>> = BTreeMap::new();
        for (name, pid, uid) in services {
            if *pid != 0 {
                known
                    .main
                    .insert(*pid, (Owner::Service(name.clone()), None));
            }
            service_users.entry(*uid).or_default().push(name);
        }
        for (uid, names) in service_users {
            // root and users several services share name nobody in particular
            if uid != 0 && names.len() == 1 {
                known.users.insert(uid, Owner::Service(names[0].to_owned()));
            }
        }
        for (app, uid, instances) in apps {
            for (role, pid) in instances {
                if *pid != 0 {
                    known
                        .main
                        .insert(*pid, (Owner::App(app.clone()), Some(*role)));
                }
            }
            if *uid != 0 {
                known.users.insert(*uid, Owner::App(app.clone()));
            }
        }
        known
    }

    /// The owner of `pid` and whether it is the owner's main process.
    pub fn owner(&self, pid: u32, table: &BTreeMap<u32, &Raw>) -> (Owner, bool) {
        if let Some((owner, _)) = self.main.get(&pid) {
            return (owner.clone(), true);
        }
        let mut at = table.get(&pid).map(|p| p.ppid);
        for _ in 0..MAX_DEPTH {
            let Some(parent) = at.filter(|p| *p != 0) else {
                break;
            };
            if let Some((owner, _)) = self.main.get(&parent) {
                return (owner.clone(), false);
            }
            at = table.get(&parent).map(|p| p.ppid);
        }
        let by_user = table.get(&pid).and_then(|p| self.users.get(&p.uid));
        (by_user.cloned().unwrap_or(Owner::System), false)
    }

    /// The program of app `app` that `pid` belongs to (its own one, or the one among its
    /// ancestors); `None` when none of the app's programs is an ancestor.
    pub fn app_role(&self, pid: u32, table: &BTreeMap<u32, &Raw>) -> Option<Role> {
        let mut at = Some(pid);
        for _ in 0..MAX_DEPTH {
            let p = at.filter(|p| *p != 0)?;
            if let Some((Owner::App(_), role)) = self.main.get(&p) {
                return *role;
            }
            at = table.get(&p).map(|r| r.ppid);
        }
        None
    }
}

/// The processes by id.
pub fn table(processes: &[Raw]) -> BTreeMap<u32, &Raw> {
    processes.iter().map(|p| (p.pid, p)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(pid: u32, ppid: u32, uid: u32) -> Raw {
        Raw {
            pid,
            ppid,
            name: format!("p{pid}"),
            uid,
            memory_bytes: 0,
            threads: 1,
            run_ns: 0,
            disk: Default::default(),
        }
    }

    #[test]
    fn processes_belong_to_their_app_service_or_the_system() {
        let procs = vec![
            raw(1, 0, 0),
            raw(10, 1, 822),
            raw(11, 10, 822),
            raw(20, 1, 0),
            raw(30, 20, 20001),
            raw(31, 30, 20001),
            raw(32, 1, 20001),
            raw(40, 1, 822),
            raw(50, 1, 0),
            raw(60, 1, 900),
        ];
        let apps = vec![("files".to_owned(), 20001, vec![(Role::Ui, 30)])];
        let services = vec![
            ("calendard".to_owned(), 10, 822),
            ("launcher".to_owned(), 20, 0),
            ("a".to_owned(), 0, 900),
            ("b".to_owned(), 0, 900),
        ];
        let known = Known::new(&apps, &services);
        let t = table(&procs);
        let owner = |pid| known.owner(pid, &t);
        assert_eq!(owner(10), (Owner::Service("calendard".into()), true));
        assert_eq!(owner(11), (Owner::Service("calendard".into()), false));
        assert_eq!(owner(30), (Owner::App("files".into()), true));
        // the app's helper belongs to the app, not to the launcher that started the cell
        assert_eq!(owner(31), (Owner::App("files".into()), false));
        // a process of the app's user elsewhere in the tree: still the app's
        assert_eq!(owner(32), (Owner::App("files".into()), false));
        // the service's own user elsewhere: the service's
        assert_eq!(owner(40), (Owner::Service("calendard".into()), false));
        // root and a user two services share: the system
        assert_eq!(owner(50), (Owner::System, false));
        assert_eq!(owner(60), (Owner::System, false));
        assert_eq!(owner(1), (Owner::System, false));
        assert_eq!(known.app_role(31, &t), Some(Role::Ui));
        assert_eq!(known.app_role(11, &t), None);
    }

    #[test]
    fn a_loop_in_the_parent_chain_ends() {
        let procs = vec![raw(5, 6, 1), raw(6, 5, 1)];
        let known = Known::default();
        assert_eq!(known.owner(5, &table(&procs)), (Owner::System, false));
        assert_eq!(known.app_role(5, &table(&procs)), None);
    }
}
