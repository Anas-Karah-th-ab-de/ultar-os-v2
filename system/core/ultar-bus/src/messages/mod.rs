//! The first real contracts of Ultar OS.
//!
//! | Name | Kind | Retained | Owner |
//! |---|---|---|---|
//! | `devices.capabilities` | topic | yes | `devd` |
//! | `devices.driver_state` | topic | no | `devd` |
//! | `devices.list` / `switch` / `rollback` / `clear_quarantine` / `rescan` / `shutdown` | calls | – | `devd` |
//! | `devices.identity` | call (Settings and the phone only) | – | `devd` |
//! | `notify.post` | call | – | notification service |
//! | `notify.posted` | topic | no | notification service |
//! | `settings.get` / `settings.set` | calls | – | `settingsd` |
//! | `settings.changed` | topic | no | `settingsd` |
//! | `settings.reset` / `list` / `confirm` / `revert` / `set_displays` / `shutdown` | calls | – | `settingsd` |
//! | `settings.pending` / `settings.pending_resolved` | topics | no | `settingsd` |
//! | `settings.store_report` | topic | yes | `settingsd` |
//! | `settings.person` | topic | yes | `settingsd` (whose own values are in effect now) |
//! | `settings.write_state` | topic | yes | `settingsd` (a write failed after the answer, or works again) |
//! | `settings.set_accessibility` / `settings.accessibility` | calls (only `accessibility.*`) | – | `settingsd` |
//! | `power.state` | topic | yes | power service |
//! | `shell.mode` | topic | yes | shell |
//! | `shell.windows` | topic | yes | shell; only the launcher takes it (light sleep of apps) |
//! | `shell.person` | topic | yes | shell: whose desktop it shows; only the lock screen takes it |
//! | `log.query` / `log.stats` | calls | – | log service |
//! | `init.status` / `init.control` | calls | – | `ultar-init` |
//! | `launcher.list` / `start` / `stop` / `permissions` / `grant` / `revoke` / `install` / `uninstall` / `install_foreign` | calls | – | `ultar-launcher` |
//! | `launcher.free_items` / `free` | calls (installer only) | – | `ultar-launcher` |
//! | `launcher.opening` / `take_opening` | topic / call | no | `ultar-launcher` (an address for an app that runs) |
//! | `launcher.cache_items` / `cache_free` | calls (installer only) | – | `ultar-launcher` |
//! | `launcher.history` / `rollback` | calls (`rollback`: installer only) | – | `ultar-launcher` |
//! | `launcher.job_run` / `job_stop` | calls (the mesh only) | – | `ultar-launcher` |
//! | `launcher.progress` | topic | no | `ultar-launcher` |
//! | `launcher.place_areas` / `place_list` / `place_open` / `place_unlock` / `place_lock` / `share_add` / `share_list` / `share_remove` | calls (Files only) | – | `ultar-launcher`, the file broker (see [`launcher`], OFFEN-PLAN 9.5) |
//! | `launcher.peer_list` / `peer_ticket` | calls (the mesh only) | – | `ultar-launcher`: what is shared with a paired device |
//! | `launcher.person_front` / `person_end` | calls (the session service only) | – | `ultar-launcher`: whose files and app data are in place (`docs/architecture/adr-personen.md`) |
//! | `launcher.person_remove` | call (the account service only) | – | `ultar-launcher`: a removed account's files |
//! | `launcher.person_wanted` | topic | no | `ultar-launcher`: it started again, who is in front? |
//! | `launcher.locales` | topic | no | `ultar-launcher` (a language pack came or went) |
//! | `launcher.file_used` | topic | no | `ultar-launcher` (an app opened or saved a file; only the shell hears it) |
//! | `apptest.start` / `stop` / `report` | calls (Settings and the helper) | – | `ultar-apptestd`: the test mode for one's own applications |
//! | `apptest.state` | topic | yes | `ultar-apptestd` |
//! | `foreign.inspect` / `install` / `list` / `set_choices` / `remove` / `runtime_state` / `runtime_update` | calls | – | service for apps from other systems (`ultar-foreign`) |
//! | `foreign.progress` / `foreign.changed` | topics | no | `ultar-foreign` |
//! | `auth.users` / `verify` / `set_secret` | calls | – | `ultar-authd` |
//! | `sysdialog.permission` / `authenticate` | calls | – | `ultar-sysdialog` |
//! | `display.outputs` | topic | yes | display service (`ultar-displayd`) |
//! | `display.identify` / `display.detect` / `apply` / `keep` / `revert` | calls | – | display service (`ultar-displayd`) |
//! | `account.state` | topic | yes | account service |
//! | `account.features` | topic | yes | account service (only the paid functions) |
//! | `account.helper_ticket` | call | – | account service (only for the cloud model service) |
//! | `account.status` / `sign_in` / `sign_out` / `create` / `set_server` / `set_service` / `change_password` / `delete` / `device_sign_out` / `device_remove` | calls | – | account service |
//! | `account.users` | topic | yes | account service (`ultar-accountd`) |
//! | `account.removed` | topic | yes | account service: whose things the services delete |
//! | `account.users_list` / `user_create` / `user_rename` / `user_picture` / `user_password` / `user_kind` / `user_auto_login` / `user_remove` / `user_picture_get` / `session` | calls | – | account service |
//! | `auth.update_user` / `remove_user` | calls | – | `ultar-authd` (for the account service) |
//! | `session.state` | topic | yes | session service (`ultar-sessiond`) |
//! | `session.users` / `signed_in` / `switch_user` / `sign_out` | calls | – | session service |
//! | `power.actions` | topic | yes | power service (`ultar-powerd`) |
//! | `power.suspend` / `restart` / `off` / `torch` / `vibrate` | calls | – | power service |
//! | `init.power` | call | – | `ultar-init` (for the power service) |
//! | `lock.lock` | call | – | `ultar-lock` (copy of the shell work's contract) |
//! | `lock.state` | topic | yes | lock screen: the session is locked or not (see [`lock`]) |
//! | `notify.invoke` / `dismiss` / `list` / `take_invoked` | calls | – | notification service (`ultar-notifyd`) |
//! | `notify.dismissed` / `notify.invoked` | topics | no | notification service |
//! | `calendar.day` / `add` / `remove` | calls | – | calendar service (`ultar-calendard`) |
//! | `calendar.changed` | topic | no | calendar service |
//! | `contacts.list` / `get` / `add` / `update` / `remove` | calls | – | contacts service (`ultar-contactsd`) |
//! | `contacts.changed` | topic | no | contacts service |
//! | `audio.state` | topic | yes | audio service (`ultar-audiod`) |
//! | `audio.streams` | topic | yes | audio service; only the launcher takes it (light sleep of apps) |
//! | `audio.set_volume` / `set_mute` / `outputs` / `set_output` | calls | – | audio service |
//! | `audio.app_streams` / `set_app_volume` / `watch_level` | calls | – | audio service (Settings, shell) |
//! | `audio.prepare_mic` | call | – | an app that records only with the person's word (camera); the audio service asks the system dialog |
//! | `audio.mic_apps` / `forget_mic` | calls | – | Settings › Apps: which system apps may record "always", taking it back |
//! | `audio.level` | topic | no | audio service; only Settings and the shell take it |
//! | `media.state` | topic | yes | media service (`ultar-mediad`) |
//! | `media.command` | topic | no | media service |
//! | `media.update` / `release` / `play_pause` / `next` / `previous` | calls | – | media service |
//! | `capture.screenshot` / `capture.text` | calls | – | screenshot service (`ultar-captured`) |
//! | `capture.tree` / `.at` / `.region` | calls | – | the same: texts and controls for the helper |
//! | `ocr.read` | call | – | text recognition service (`ultar-ocrd`) |
//! | `store.search` | call | – | the Store's background service, asked by the helper (see [`store`]) |
//! | `pdf.look`, `sheet.look`, `sheet.change`, `doc.look`, `doc.change` | call | – | the document apps' programs with `--helper`, asked by the helper (see [`doc_actions`]) |
//! | `docsign.sign_pdf` | call | – | document signing service (`ultar-docsignd`, see [`docsign`]) |
//! | `sysdialog.doc_sign` | call | – | `ultar-sysdialog`, asked by the document signing service |
//! | `shell.places` / `arrange` | calls | - | desktop shell; only the helper asks where the windows stand and puts them there again ([`shell_places`]) |
//! | `timestamp.stamp` | call | – | time stamp service (`ultar-stampd`, see [`timestamp`]), asked by the document signing service |
//! | `shell.ask_about` | topic | no | the handbook app (`ultar-manual`); the shell opens the helper with a question about the section ([`shell`]) |
//! | `sysdialog.memory_forget` | call | – | `ultar-sysdialog`, asked by Settings before it forgets what the helper keeps ([`agent_memory`]) |
//! | `print.printers` / `add` / `remove` / `print` | calls | – | print service (`ultar-printd`, see [`print`]) |
//! | `sysdialog.print` | call | – | `ultar-sysdialog`, asked by the print service |
//! | `office.tools` / `describe` / `read` / `change` | calls | – | the office suite's service for the helper (`ultar-office-agent` in the cell of the app `office-suite`, see [`office`]) |
//! | `appbuilder.check_project` / `build_package` / `install_package` / `app_templates` / `app_start` / `app_change` / `app_show` | calls | – | the App-Builder's service for the helper (`ultar-appbuilder-agent` in the cell of the app `km-code-craft.appbuilder`, see [`appbuilder`]) |
//! | `codewerk.act` | call | – | the Code-Werkstatt's service for the helper: programming an app in Rust and rebuilding a Windows program (`ultar-codewerk-agent` in the cell of the app `km-code-craft.codewerk`, see [`codewerk`]) |
//! | `update.progress` | topic | yes | update service (`ultar-updated`, see [`update`]) |
//! | `camera.prepare` | call | – | camera service for apps from other systems (`ultar-camerad`) |
//! | `net.state` | topic | yes | network service (`ultar-netd`) |
//! | `net.firewall` | topic | yes | network service (the kernel's barrier, see [`firewall`]) |
//! | `net.set_wifi` / `set_airplane` / `scan` / `connect` | calls | – | network service |
//! | `net.wifi` | topic | yes | network service (Wi-Fi connection) |
//! | `net.networks` / `join` / `disconnect` / `forget` / `known` | calls | – | network service |
//! | `net.join_hidden` / `saved` / `set_auto_connect` / `try_ipv4` / `keep_ipv4` / `revert_ipv4` | calls | – | network service |
//! | `net.rules` / `set_rule` | calls | – | network service (metered, metric, role, trust, names per network) |
//! | `net.app_rules` / `set_app_rule` | calls | – | network service (which networks an app uses) |
//! | `net.wifi_cards` | topic | yes | network service (every Wi-Fi card with its connection) |
//! | `net.leave` / `rates` | calls | – | network service (leave one of several networks; internet rates) |
//! | `net.ipv6` | topic | yes | network service (IPv6 on or off, address, name servers) |
//! | `net.set_ipv6` | call | – | network service (a network's fixed IPv6 address) |
//! | `net.ipv4_trial` | topic | yes | network service (fixed address waiting for "keep") |
//! | `vpn.state` | topic | yes | VPN service (`ultar-vpnd`) |
//! | `vpn.import` / `set` / `remove` | calls | – | VPN service |
//! | `bluetooth.state` | topic | yes | Bluetooth service (`ultar-btd`) |
//! | `bluetooth.set` / `devices` / `connect` / `disconnect` | calls | – | Bluetooth service |
//! | `tasks.snapshot` / `services` / `end` / `service` | calls | – | task service (`ultar-taskd`) |
//! | `volumes.state` | topic | yes | removable-drive service (`ultar-volumed`) |
//! | `volumes.eject` / `mount` / `format` / `usage` | calls | – | removable-drive service |
//! | `volumes.unlock` | call | – | removable-drive service (an encrypted drive, see [`volumes_crypt`]) |
//! | `volumes.disks`, `disk_change` | call | – | removable-drive service (disks and partitions, see [`volumes_disks`]) |
//! | `sysdialog.drive_password` | call | – | `ultar-sysdialog`, asked by the removable-drive service |
//! | `files.picked` | topic | no | Files as the picker of a file or folder (see [`filepick`]) |
//! | `call.state` | topic | yes | call service (`ultar-call`, see [`call`]) |
//! | `call.dial` / `answer` / `hangup` / … | calls | – | call service |
//! | `modem.state` | topic | yes | modem service (`ultar-ril`, see [`modem`]) |
//! | `modem.dial` / `answer` / `release` / `hold` / `dtmf` / `mute` | calls | – | modem service |
//! | `modem.imei` | call | – | modem service (Settings, phone app) |
//! | `mesh.state` | topic | yes | device mesh (`ultar-mesh`, see [`mesh`]) |
//! | `mesh.handoff_incoming` / `handoff_progress` / `clipboard` | topics | no | device mesh |
//! | `mesh.set_enabled` / `pair_begin` / `pair_join` / `unpair` / `set_rights` / `set_activity` / `handoff_targets` / `handoff_send` / `handoff_answer` / `send_file` / `clipboard_set` | calls | – | device mesh |
//! | `mesh.think` / `mesh.models` | calls | – | device mesh (lending the language model, see [`mesh_model`]) |
//! | `mesh.received` | topic | no | a file arrived from a paired device (see [`mesh_received`]) |
//! | `mesh.inbox` / `set_inbox` | calls | – | the folder for received files, chosen in Settings (see [`mesh_received`]) |
//! | `mesh.peer_list` / `peer_fetch` | calls (Files only) | – | device mesh: what a paired device shares, read through its mesh (see [`mesh_browse`], OFFEN-PLAN 9.6c) |
//! | `mesh.act` | call | – | device mesh (the helper of a paired device acts there, see [`mesh_remote`]) |
//! | `llm.state` | topic | yes | language-model service (see [`llm`]) |
//! | `llm.complete` | call | – | language-model service |
//! | `llm.cancel` | call | – | language-model service: ends the answers the caller waits for (the helper only) |
//! | `llm.complete_stream` / `llm.piece` | call / topic | – / no | language-model service: the answer piece by piece while the model writes (the helper only) |
//! | `llmcloud.state` | topic | yes | cloud model, the helper's last way to think (see [`llm_cloud`]) |
//! | `llmcloud.set_key`, `llmcloud.clear_key`, `llmcloud.set_limits`, `llmcloud.complete` | call | – | cloud model |
//! | `agent.state` | topic | yes | local helper (`ultar-agentd`, see [`agent`]) |
//! | `agent.operating` | topic | yes | local helper: the app it operates in a step (see [`agent_marks`]) |
//! | `agent.ask` | call | – | local helper |
//! | `agent.reach` | topic | yes | what the helper reaches (see [`agent_reach`]) |
//! | `agent.activity` | topic | yes | what the helper did lately |
//! | `agent.progress` | topic | – | each step of the request being answered |
//! | `agent.clear_activity` | call | – | local helper (the Settings app only) |
//! | `agent.cancel` | call | – | local helper: stop what it is doing now |
//! | `agent.card` | topic | – | each request as a card (working, needs you, done, stopped) |
//! | `agent.suggestion` | topic | no | local helper: one thing it proposes by itself, off until the person switches it on ([`agent_suggest`]) |
//! | `agent.suggestion_answer` | call | – | local helper: "Do it" or "Not now" (the shell only) |
//! | `agent.undo` | call | – | local helper: take back the changes of one request (the shell and Settings only, see [`agent_undo`]) |
//! | `agent.memory` / `memory_forget` / `memory_edit` | calls | – | local helper: the person reads, changes and removes the notes and tasks it keeps (Settings only, see [`agent_memory`]) |
//! | `agent.flows` / `flow_put` / `flow_switch` / `flow_delete` | calls | – | local helper: the person's routines – list, keep (agreed to in the system dialog), on/off, delete (Settings only, see [`agent_flows`]) |
//! | `net.join_sign_in` / `set_wired_sign_in` | calls | – | network service: networks that ask for a sign-in (802.1X, see [`net::SignIn`]) |
//! | `net.wired_sign_in` | topic | yes | network service: the sign-in at a cable |
//! | `eap.begin` / `packet` / `end` | calls | – | sign-in service (`ultar-eapd`, the network service only, see [`eap`]) |
//! | `folders.watch` / `unwatch` | calls | – | folder watch (`ultar-folderwatch`): watch a folder the person chose (Settings only, see [`folder_watch`]) |
//! | `folders.added` | topic | no | folder watch: something new in a watched folder – its id only (the helper only) |
//! | `voice.state` | topic | yes | voice control service (`ultar-voiced`, see [`voice`]) |
//! | `voice.set_enabled` / `set_language` / `set_model` / `enroll` / `forget` / `test` / `set_locked` | calls | - | voice control service |
//! | `audio.mic` | topic | no | microphone chunks of the audio service, only while `audio.capture` is on |
//! | `audio.capture` / `audio.play` | calls | - | the voice service asks the audio service for the microphone stream and plays clips |
//! | `ssh.state` | topic | yes | developer access's switch (`ultar-sshd schalter`): on, number of keys (see [`ssh`]) |
//! | `ssh.keys`, `ssh.add_key`, `ssh.remove_key` | call | – | the developer access's key list, changed only after the system dialog's grant |
//! | `sensor.camera` | topic | yes | camera service: who gets the camera's pictures (see [`sensor`]) |
//! | `security.state` | topic | yes | `ultar-init`: what the start proved (see [`security`]) |
//! | `settings.history` / `undo` | calls | – | `settingsd`: what changed, and back (see [`settings_history`]) |
//!
//! Every user-visible string is a [`crate::Text`] (i18n key + arguments).

pub mod account_device;
pub mod account_local;
pub mod account_service;
pub mod agent;
pub mod agent_flows;
pub mod agent_marks;
pub mod agent_memory;
pub mod agent_reach;
pub mod agent_suggest;
pub mod agent_undo;
pub mod agent_words;
pub mod app_set;
pub mod appbuilder;
pub mod apptest;
pub mod audio;
pub mod auth;
pub mod auth_admin;
pub mod bluetooth;
pub mod calendar;
pub mod call;
pub mod camera;
pub mod capture;
pub mod capture_sight;
pub mod codewerk;
pub mod contacts;
pub mod device_service;
pub mod devices;
pub mod display_service;
pub mod doc_actions;
pub mod docsign;
pub mod eap;
pub mod filepick;
pub mod firewall;
pub mod folder_watch;
pub mod foreign;
pub mod foreign_android;
pub mod init;
pub mod launcher;
mod launcher_files;
mod launcher_history;
mod launcher_jobs;
mod launcher_opening;
mod launcher_own;
mod launcher_people;
mod launcher_places;
mod launcher_sleep;
mod launcher_space;
mod launcher_used;
pub mod llm;
pub mod llm_cloud;
pub mod lock;
pub mod log;
pub mod media;
pub mod mesh;
pub mod mesh_browse;
pub mod mesh_calls;
pub mod mesh_dialog;
pub mod mesh_media;
pub mod mesh_model;
pub mod mesh_received;
pub mod mesh_relay;
pub mod mesh_remote;
pub mod mesh_view;
pub mod model;
pub mod modem;
pub mod net;
pub mod notify;
pub mod notify_mirror;
pub mod ocr;
pub mod office;
pub mod power;
pub mod print;
pub mod security;
pub mod sensor;
pub mod session;
pub mod settings;
mod settings_access;
mod settings_ext;
pub mod settings_history;
pub mod shell;
pub mod shell_places;
pub mod ssh;
pub mod store;
pub mod sysdialog;
pub mod tasks;
pub mod timestamp;
pub mod update;
pub mod voice;
pub mod volumes;
pub mod volumes_crypt;
pub mod volumes_disks;
pub mod vpn;
pub mod web_lookup;

#[cfg(test)]
mod tests {
    use crate::message::{Call, Topic};
    use crate::topic::{is_valid_name, is_valid_segment_name};

    fn check_topic<T: Topic>() {
        assert!(is_valid_name(T::TOPIC), "{}", T::TOPIC);
        assert!(T::VERSION >= 1);
    }

    fn check_call<C: Call>() {
        assert!(is_valid_name(C::SERVICE), "{}", C::SERVICE);
        assert!(is_valid_segment_name(C::METHOD), "{}", C::METHOD);
        assert!(C::VERSION >= 1);
    }

    #[test]
    fn the_lock_state_and_the_helpers_undo_have_valid_names() {
        check_topic::<super::lock::LockStatus>();
        check_call::<super::agent_undo::Undo>();
        check_call::<super::agent_suggest::SuggestionAnswer>();
        check_topic::<super::agent_suggest::Suggestion>();
        check_call::<super::agent_memory::Memory>();
        check_call::<super::agent_memory::MemoryForget>();
        check_call::<super::agent_memory::MemoryEdit>();
        check_call::<super::agent_flows::Flows>();
        check_call::<super::agent_flows::FlowPut>();
        check_call::<super::agent_flows::FlowSwitch>();
        check_call::<super::agent_flows::FlowDelete>();
        check_call::<super::net::JoinSignIn>();
        check_call::<super::net::SetWiredSignIn>();
        check_topic::<super::net::WiredSignIn>();
        check_call::<super::eap::Begin>();
        check_call::<super::eap::Packet>();
        check_call::<super::eap::End>();
        check_call::<super::folder_watch::Watch>();
        check_call::<super::folder_watch::Unwatch>();
        check_topic::<super::folder_watch::FolderAdded>();
        check_call::<super::llm::CompleteStream>();
        check_topic::<super::llm::Piece>();
    }

    #[test]
    fn the_reports_for_the_light_sleep_have_valid_names() {
        check_topic::<super::shell::ShellWindows>();
        check_call::<super::shell_places::Places>();
        check_call::<super::shell_places::Arrange>();
        check_topic::<super::audio::AudioStreams>();
    }

    #[test]
    fn all_contract_names_are_valid() {
        check_topic::<super::devices::Capabilities>();
        check_topic::<super::devices::DriverState>();
        check_call::<super::devices::DeviceIdentity>();
        check_topic::<super::notify::Posted>();
        check_topic::<super::settings::Changed>();
        check_topic::<super::power::PowerState>();
        check_topic::<super::shell::ShellMode>();
        check_topic::<super::call::CallState>();
        check_call::<super::call::Dial>();
        check_call::<super::notify::Post>();
        check_call::<super::init::Status>();
        check_call::<super::init::Control>();
        check_call::<super::launcher::List>();
        check_call::<super::launcher::Start>();
        check_call::<super::launcher::Stop>();
        check_call::<super::launcher::Permissions>();
        check_call::<super::launcher::Grant>();
        check_call::<super::launcher::Revoke>();
        check_call::<super::launcher::Install>();
        check_call::<super::launcher::Uninstall>();
        check_call::<super::launcher::History>();
        check_call::<super::launcher::Rollback>();
        check_call::<super::auth::Users>();
        check_call::<super::auth::Verify>();
        check_call::<super::auth::SetSecret>();
        check_call::<super::sysdialog::AskPermission>();
        check_call::<super::sysdialog::Authenticate>();
        check_call::<super::lock::Lock>();
        check_call::<super::settings::Get>();
        check_call::<super::settings::Set>();
        check_call::<super::settings::Reset>();
        check_call::<super::settings::ListRequest>();
        check_call::<super::settings::Confirm>();
        check_call::<super::settings::Revert>();
        check_call::<super::settings::SetDisplays>();
        check_call::<super::settings::Shutdown>();
        check_call::<super::settings::SetAccessibility>();
        check_call::<super::settings::Accessibility>();
        check_topic::<super::settings::PendingConfirmation>();
        check_topic::<super::settings::PendingResolved>();
        check_topic::<super::settings::StoreReport>();
        check_topic::<super::display_service::Outputs>();
        check_call::<super::display_service::Identify>();
        check_call::<super::display_service::Detect>();
        check_call::<super::display_service::Apply>();
        check_call::<super::display_service::Keep>();
        check_call::<super::display_service::Revert>();
        check_topic::<super::account_local::LocalUsers>();
        check_call::<super::account_local::CreateUser>();
        check_call::<super::account_local::RemoveUser>();
        check_call::<super::account_local::SetSession>();
        check_call::<super::auth::Users>();
        check_call::<super::auth::Verify>();
        check_call::<super::auth::SetSecret>();
        check_call::<super::auth_admin::UpdateUser>();
        check_call::<super::auth_admin::RemoveUser>();
        check_call::<super::sysdialog::AskPermission>();
        check_call::<super::sysdialog::Authenticate>();
    }

    #[test]
    fn account_contract_names_are_valid() {
        check_topic::<super::account_service::AccountState>();
        check_topic::<super::account_service::AccountFeatures>();
        check_call::<super::account_service::HelperTicket>();
        check_call::<super::account_service::SignIn>();
    }

    #[test]
    fn task_service_contract_names_are_valid() {
        check_call::<super::tasks::Snapshot>();
        check_call::<super::tasks::Services>();
        check_call::<super::tasks::End>();
        check_call::<super::tasks::ServiceControl>();
    }

    #[test]
    fn device_service_contract_names_are_valid() {
        check_topic::<super::volumes::VolumesState>();
        check_topic::<super::filepick::Picked>();
        check_call::<super::volumes::Eject>();
        check_call::<super::volumes::Mount>();
        check_call::<super::volumes_crypt::Unlock>();
        check_call::<super::volumes_disks::Disks>();
        check_call::<super::volumes_disks::ChangeDisk>();
        check_call::<super::volumes_crypt::AskDrivePassword>();
        check_topic::<super::bluetooth::BluetoothState>();
        check_call::<super::bluetooth::Set>();
        check_call::<super::bluetooth::Devices>();
        check_call::<super::bluetooth::Connect>();
        check_call::<super::bluetooth::Disconnect>();
        check_call::<super::bluetooth::Scan>();
        check_call::<super::bluetooth::Pair>();
        check_call::<super::bluetooth::Forget>();
        check_call::<super::bluetooth::PairConfirm>();
        check_topic::<super::net::NetState>();
        check_call::<super::net::SetWifi>();
        check_call::<super::net::SetAirplane>();
        check_call::<super::net::Scan>();
        check_call::<super::net::Connect>();
        check_call::<super::capture::Screenshot>();
        check_call::<super::capture::Text>();
        check_call::<super::capture::Focus>();
        check_call::<super::capture_sight::Tree>();
        check_call::<super::capture_sight::At>();
        check_call::<super::capture_sight::Region>();
        check_call::<super::ocr::Read>();
        check_call::<super::store::Search>();
        check_call::<super::doc_actions::PdfLook>();
        check_call::<super::doc_actions::SheetLook>();
        check_call::<super::doc_actions::SheetChange>();
        check_call::<super::doc_actions::DocLook>();
        check_call::<super::doc_actions::DocChange>();
        check_call::<super::docsign::SignPdf>();
        check_call::<super::docsign::AskDocSign>();
        check_call::<super::timestamp::Stamp>();
        check_call::<super::print::Printers>();
        check_call::<super::print::AddPrinter>();
        check_call::<super::print::RemovePrinter>();
        check_call::<super::print::PrintJob>();
        check_call::<super::print::AskPrint>();
        check_call::<super::power::Vibrate>();
        check_call::<super::office::Tools>();
        check_call::<super::office::Read>();
        check_call::<super::office::Change>();
        check_call::<super::appbuilder::CheckProject>();
        check_call::<super::appbuilder::BuildPackage>();
        check_call::<super::appbuilder::InstallPackage>();
        check_call::<super::appbuilder::AppTemplates>();
        check_call::<super::appbuilder::StartApp>();
        check_call::<super::appbuilder::ChangeApp>();
        check_call::<super::appbuilder::ShowApp>();
        check_call::<super::codewerk::Act>();
        check_call::<super::mesh_received::Inbox>();
        check_call::<super::mesh_received::SetInbox>();
        check_call::<super::camera::Prepare>();
    }

    #[test]
    fn sound_service_contract_names_are_valid() {
        check_topic::<super::media::MediaState>();
        check_topic::<super::media::Command>();
        check_call::<super::media::Update>();
        check_call::<super::media::Release>();
        check_call::<super::media::PlayPause>();
        check_call::<super::media::Next>();
        check_call::<super::media::Previous>();
        check_topic::<super::audio::AudioState>();
        check_call::<super::audio::SetVolume>();
        check_call::<super::audio::SetMute>();
        check_call::<super::audio::Outputs>();
        check_call::<super::audio::SetOutput>();
    }

    #[test]
    fn app_service_contract_names_are_valid() {
        check_call::<super::foreign::Inspect>();
        check_call::<super::foreign::Install>();
        check_call::<super::foreign::List>();
        check_call::<super::foreign::SetChoices>();
        check_call::<super::foreign::Remove>();
        check_call::<super::foreign::RuntimeState>();
        check_call::<super::foreign::RuntimeUpdate>();
        check_topic::<super::foreign::Progress>();
        check_topic::<super::foreign::Changed>();
        check_call::<super::launcher::InstallForeign>();
        check_call::<super::launcher::JobRun>();
        check_call::<super::launcher::JobStop>();
        check_call::<super::calendar::Day>();
        check_call::<super::calendar::Add>();
        check_call::<super::calendar::Remove>();
        check_topic::<super::calendar::Changed>();
        check_call::<super::contacts::List>();
        check_call::<super::contacts::Get>();
        check_call::<super::contacts::Add>();
        check_call::<super::contacts::Update>();
        check_call::<super::contacts::Remove>();
        check_topic::<super::contacts::Changed>();
        check_call::<super::notify::Invoke>();
        check_call::<super::notify::Dismiss>();
        check_call::<super::notify::List>();
        check_call::<super::notify::TakeInvoked>();
        check_topic::<super::notify::Dismissed>();
        check_topic::<super::notify::InvokedHint>();
        check_call::<super::lock::Lock>();
        check_topic::<super::session::SessionState>();
        check_call::<super::session::Users>();
        check_call::<super::session::SignedIn>();
        check_call::<super::session::SwitchUser>();
        check_call::<super::session::SignOut>();
        check_topic::<super::power::PowerActions>();
        check_call::<super::power::Suspend>();
        check_call::<super::power::Restart>();
        check_call::<super::power::PowerOff>();
        check_call::<super::init::Power>();
    }

    #[test]
    fn mesh_call_contract_names_are_valid() {
        check_call::<super::mesh_calls::CallOffer>();
        check_call::<super::mesh_calls::CallAnswer>();
        check_call::<super::mesh_calls::CallEnd>();
        check_call::<super::mesh_calls::CallAudioIn>();
        check_call::<super::mesh_calls::NoteMirror>();
        check_topic::<super::mesh_calls::CallIncoming>();
        check_topic::<super::mesh_calls::CallProgress>();
        check_topic::<super::mesh_calls::CallAudio>();
        check_topic::<super::mesh_calls::NoteRemote>();
        check_call::<super::mesh_calls::CallMeshMute>();
        check_topic::<super::mesh_calls::MeshCallState>();
    }

    #[test]
    fn mesh_media_and_mirror_contract_names_are_valid() {
        check_call::<super::mesh_media::MediaOpen>();
        check_call::<super::mesh_media::MediaPcmOut>();
        check_call::<super::mesh_media::MediaCtlOut>();
        check_call::<super::mesh_media::SetThere>();
        check_call::<super::mesh_media::ThereVolume>();
        check_call::<super::mesh_media::TherePause>();
        check_call::<super::mesh_media::TherePush>();
        check_call::<super::notify_mirror::PostEx>();
        check_topic::<super::mesh_media::MediaIncoming>();
        check_topic::<super::mesh_media::MediaPcmIn>();
        check_topic::<super::mesh_media::MediaControl>();
        check_topic::<super::mesh_media::MediaProgress>();
        check_topic::<super::mesh_media::ThereState>();
    }

    #[test]
    fn voice_contract_names_are_valid() {
        check_topic::<super::voice::VoiceState>();
        check_call::<super::voice::SetEnabled>();
        check_call::<super::voice::SetLanguage>();
        check_call::<super::voice::SetModel>();
        check_call::<super::voice::Enroll>();
        check_call::<super::voice::Test>();
        check_call::<super::voice::SetLocked>();
        check_call::<super::voice::Forget>();
        check_call::<super::voice::Capture>();
        check_call::<super::voice::Play>();
        check_topic::<super::voice::MicChunk>();
    }

    fn retained<T: Topic>() -> (&'static str, bool) {
        (T::TOPIC, T::RETAINED)
    }

    #[test]
    fn retained_topics_are_the_state_topics() {
        let table = [
            retained::<super::devices::Capabilities>(),
            retained::<super::power::PowerState>(),
            retained::<super::shell::ShellMode>(),
            retained::<super::devices::DriverState>(),
            retained::<super::notify::Posted>(),
            retained::<super::settings::Changed>(),
            retained::<super::voice::VoiceState>(),
            retained::<super::voice::MicChunk>(),
            retained::<super::shell::ShellWindows>(),
            retained::<super::shell::ShellPerson>(),
            retained::<super::audio::AudioStreams>(),
            retained::<super::account_local::RemovedAccounts>(),
        ];
        let expected = [
            ("devices.capabilities", true),
            ("power.state", true),
            ("shell.mode", true),
            ("devices.driver_state", false),
            ("notify.posted", false),
            ("settings.changed", false),
            ("voice.state", true),
            // the microphone is a stream, not a state: nothing is kept for late subscribers
            ("audio.mic", false),
            // whole sets for the launcher: it must hear them when it starts later
            ("shell.windows", true),
            // the lock screen may start after the shell
            ("shell.person", true),
            ("audio.streams", true),
            // a service that rests or starts later deletes what it keeps then
            ("account.removed", true),
        ];
        assert_eq!(table, expected);
    }
}
