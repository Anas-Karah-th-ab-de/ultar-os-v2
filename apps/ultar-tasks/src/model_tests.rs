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
    assert_eq!(filtered(&list, "LOGD").len(), 1);
    assert_eq!(filtered(&list, "files").len(), 1);
    assert_eq!(filtered(&list, "  ").len(), 3);
}

#[test]
fn rows_carry_pids_as_keys_and_shares_in_the_persons_numbers() {
    let tr = crate::i18n::translator(Lang::Ar);
    let p = process(42, "x", Owner::System, 125, 2048);
    let (rows, keys) = process_rows(&[&p], &tr);
    assert_eq!(keys, vec![42]);
    assert_eq!(rows[0].len(), PROCESS_COLUMNS.len());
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
    let (srows, _) = service_rows(&list.services, &crate::i18n::translator(Lang::De));
    assert_eq!(srows[1][2], Label::key("tasks.start.demand"));
    assert_eq!(state("crashed"), Label::key("tasks.state.crashed"));
    assert_eq!(state("odd"), Label::data("odd"));
    assert_eq!(Tab::at(9), Tab::Processes);
    assert_eq!(Tab::Startup.index(), 3);
}
