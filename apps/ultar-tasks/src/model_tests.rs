use super::*;
use ultar_bus::messages::tasks::{AppService, Service};
use ultar_i18n::Lang;

fn process(pid: u32, name: &str, owner: Owner, cpu: u32, memory: u64) -> Process {
    Process {
        pid,
        ppid: 1,
        name: name.into(),
        uid: 1000,
        owner,
        cpu_permille: cpu,
        memory_bytes: memory,
        threads: 1,
        read_per_s: 0,
        written_per_s: 1000 * u64::from(cpu),
        main: false,
    }
}

#[test]
fn processes_sort_by_every_column_and_search_by_name_or_owner() {
    let mut list = vec![
        process(3, "ultar-files", Owner::App("files".into()), 10, 300),
        process(1, "ultar-init", Owner::System, 500, 100),
        process(2, "Ultar-logd", Owner::Service("logd".into()), 0, 200),
    ];
    sort_processes(&mut list, 2, false);
    assert_eq!(list[0].pid, 1);
    sort_processes(&mut list, 3, true);
    assert_eq!(list.iter().map(|p| p.pid).collect::<Vec<_>>(), [1, 2, 3]);
    sort_processes(&mut list, 0, true);
    assert_eq!(list[0].name, "ultar-files");
    sort_processes(&mut list, 4, false);
    assert_eq!(list[0].pid, 3);
    sort_processes(&mut list, 5, false);
    assert_eq!(list.iter().map(|p| p.pid).collect::<Vec<_>>(), [1, 3, 2]);
    assert_eq!(filtered(&list, "LOGD").len(), 1);
    assert_eq!(filtered(&list, "files").len(), 1);
    assert_eq!(filtered(&list, "  ").len(), 3);
}

#[test]
fn equal_processes_stand_by_name_and_pid_whichever_way_it_is_sorted() {
    let all = [
        process(9, "b", Owner::System, 0, 1),
        process(4, "a", Owner::System, 0, 1),
        process(7, "a", Owner::System, 0, 1),
        process(2, "c", Owner::System, 5, 1),
    ];
    let pids = |ascending| {
        let mut list = all.to_vec();
        sort_processes(&mut list, 2, ascending);
        list.iter().map(|p| p.pid).collect::<Vec<_>>()
    };
    assert_eq!(pids(false), [2, 4, 7, 9]);
    assert_eq!(pids(true), [4, 7, 9, 2]);
}

#[test]
fn held_rows_keep_their_order_or_their_places() {
    let sort = (2, false);
    let first = [
        process(1, "one", Owner::System, 30, 1),
        process(2, "two", Owner::System, 20, 1),
        process(3, "three", Owner::System, 10, 1),
    ];
    // turned around; "two" is gone and its pid belongs to another program; "four" is new
    let later = [
        process(1, "one", Owner::System, 0, 1),
        process(3, "three", Owner::System, 90, 1),
        process(2, "other", Owner::System, 50, 1),
        process(4, "four", Owner::System, 99, 1),
    ];
    let shown = arrange(Vec::new(), &first, sort, "", Hold::Free);
    let look = |hold| {
        let rows = arrange(shown.clone(), &later, sort, "", hold);
        let look = |r: &Row| (r.process.name.clone(), r.ended);
        rows.iter().map(look).collect::<Vec<_>>()
    };
    let list = |l: &[(&str, bool)]| -> Vec<(String, bool)> {
        l.iter().map(|(n, e)| ((*n).to_owned(), *e)).collect()
    };
    let free = [
        ("four", false),
        ("three", false),
        ("other", false),
        ("one", false),
    ];
    assert_eq!(look(Hold::Free), list(&free));
    let order = [
        ("one", false),
        ("three", false),
        ("four", false),
        ("other", false),
    ];
    assert_eq!(look(Hold::Order), list(&order));
    let places = [
        ("one", false),
        ("two", true),
        ("three", false),
        ("four", false),
        ("other", false),
    ];
    assert_eq!(look(Hold::Places), list(&places));
    // the values are the new ones, and a held row that ended goes with the next free look
    let held = arrange(shown, &later, sort, "", Hold::Places);
    assert_eq!(held[0].process.cpu_permille, 0);
    assert_eq!(arrange(held, &later, sort, "", Hold::Free).len(), 4);
}

#[test]
fn rows_carry_pids_as_keys_and_shares_in_the_persons_numbers() {
    let tr = crate::i18n::translator(Lang::Ar);
    let row = |name: &str, ended| Row {
        process: process(42, name, Owner::System, 125, 2048),
        ended,
    };
    let columns = PROCESS_COLUMNS.len();
    let both = [row("x", false), row("y", true)];
    let (rows, keys) = process_rows(&both, columns, &tr);
    assert_eq!(keys[0] & 0xffff_ffff, 42);
    // the same pid under another name is another process
    assert_ne!(keys[0], keys[1]);
    assert_eq!(rows[1][2], Label::key("tasks.process.ended"));
    // (found in the VM on 25 December 2026: "92.934", as if it were a quantity)
    let mut long = row("x", false);
    long.process.pid = 92_934;
    let de = crate::i18n::translator(Lang::De);
    let (rows_de, _) = process_rows(&[long], columns, &de);
    assert_eq!(rows_de[0][4], Label::data("92934"));
    assert_eq!(rows[0].len(), columns);
    assert_eq!(rows[0][5], Label::data(&rate(125_000, &tr)));
    assert_eq!(rows[1][5], Label::data(""));
    assert_eq!(process_rows(&both, 5, &tr).0[0].len(), 5);
    let shown = percent(125, &tr);
    assert!(shown.contains('٪') && !shown.contains("tasks."), "{shown}");
    let de = crate::i18n::translator(Lang::En);
    let plain: String = percent(125, &de)
        .chars()
        .filter(|c| !matches!(c, '\u{2068}' | '\u{2069}'))
        .collect();
    assert_eq!(plain, "12.5%");
    assert!(rate(1024, &de).ends_with("/s"));
}

#[test]
fn startup_lists_boot_services_and_app_background_programs() {
    let svc = |name: &str, start| Service {
        name: name.into(),
        state: "running".into(),
        pid: 1,
        uid: 900,
        restarts: 0,
        start,
        protected: false,
    };
    let list = ServicesReply {
        services: vec![svc("bus", Start::Boot), svc("calendard", Start::OnDemand)],
        app_services: vec![AppService {
            app: "mail".into(),
            state: "stopped".into(),
            pid: 0,
        }],
    };
    let items = startup_items(&list);
    assert_eq!(items.len(), 2);
    assert!(!items[0].app && items[1].app);
    let (rows, keys) = startup_rows(&items);
    assert_eq!(rows.len(), 2);
    assert_ne!(keys[0], keys[1]);
    // the same name as a service and as an app are two rows
    assert_ne!(name_key("x", false), name_key("x", true));
    let (srows, _) = service_rows(&list.services);
    assert_eq!(srows[1][2], Label::key("tasks.start.demand"));
    assert_eq!(state("crashed"), Label::key("tasks.state.crashed"));
    assert_eq!(state("odd"), Label::data("odd"));
    assert_eq!(Tab::at(9), Tab::Processes);
    assert_eq!(Tab::Startup.index(), 3);
}
