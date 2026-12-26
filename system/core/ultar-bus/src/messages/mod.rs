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
//! | `launcher.ask_right` | call | – | `ultar-launcher`: the person decides about a right of an app |
//! | `launcher.free_items` / `free` | calls (installer only) | – | `ultar-launcher` |
//! | `launcher.opening` / `take_opening` | topic / call | no | `ultar-launcher` (an address for an app that runs) |
//! | `launcher.cache_items` / `cache_free` | calls (installer only) | – | `ultar-launcher` |
//! | `launcher.about` | call (the Store) | – | `ultar-launcher`: names of the installed apps, and what of their room is data |
//! | `launcher.history` / `rollback` | calls (`rollback`: installer only) | – | `ultar-launcher` |
//! | `launcher.job_run` / `job_stop` | calls (the mesh only) | – | `ultar-launcher` |
//! | `launcher.progress` | topic | no | `ultar-launcher` |
//! | `launcher.place_areas` / `place_list` / `place_open` / `place_unlock` / `place_lock` / `share_add` / `share_list` / `share_remove` | calls (Files only) | – | `ultar-launcher`, the file broker (see [`launcher`], OFFEN-PLAN 9.5) |
//! | `launcher.peer_list` / `peer_ticket` | calls (the mesh only) | – | `ultar-launcher`: what is shared with a paired device |
//! | `launcher.peer_gone` | call (the mesh only) | – | `ultar-launcher`: the pairing ended, and what was shared with it |
//! | `launcher.person_front` / `person_end` / `person_none` | calls (the session service only) | – | `ultar-launcher`: whose files and app data are in place; while nobody is in front no app starts (`docs/archiv/architecture/adr-personen.md`) |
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
//! | `display.identify` / `display.detect` / `apply` / `keep` / `revert` / `add_profile` / `remove_profile` | calls | – | display service (`ultar-displayd`) |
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
//! | `init.energy` | call | – | `ultar-init` (for the power service) |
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
//! | `shell.sign` | call | - | both shells; the sign that brings the window the person asked for to the front ([`shell_sign`]) |
//! | `shell.wallpaper_room` / `wallpaper` | calls | – | desktop shell; the picture viewer hands over the person's own background as plain pixels ([`shell_wallpaper`]) |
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
//! | `net.hotspot` | topic | yes | network service (sharing the internet: state and guests) |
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
//! | `reader.state` | topic | yes | the screen reader (`ultar-reader`): reads or not, has a voice or not (see [`reader`]) |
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
pub mod device_external;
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
pub mod foreign_symbol;
pub mod init;
pub mod launcher;
mod launcher_about;
mod launcher_ask;
mod launcher_end;
mod launcher_files;
mod launcher_history;
mod launcher_jobs;
mod launcher_made;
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
pub mod notify_show;
pub mod ocr;
pub mod office;
pub mod power;
pub mod print;
pub mod reader;
pub mod security;
pub mod sensor;
pub mod session;
pub mod settings;
mod settings_access;
mod settings_ext;
pub mod settings_history;
pub mod shell;
pub mod shell_places;
pub mod shell_sign;
pub mod shell_wallpaper;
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
pub mod volumes_names;
pub mod vpn;
pub mod web_lookup;

#[cfg(test)]
#[path = "topics_tests.rs"]
mod tests;
