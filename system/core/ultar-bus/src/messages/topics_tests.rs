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
    check_call::<super::shell_sign::Sign>();
    check_call::<super::shell_wallpaper::WallpaperRoom>();
    check_call::<super::shell_wallpaper::Wallpaper>();
    check_topic::<super::audio::AudioStreams>();
}

#[test]
fn the_colour_profiles_of_displays_have_valid_names() {
    check_call::<super::display_service::AddProfile>();
    check_call::<super::display_service::RemoveProfile>();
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
