//! A folder and a network path scanned in tabs of their own (`crates/ui/src/drives.rs`, `crates/ui/src/folder_scan.rs`,
//! `docs/screens.md` § 6.16, § 6.17, § 6.14, § 2.1) in the main window over a fake C: and D: (`support/scan.rs`): a
//! folder's tab is walked and leaves no summary, is walked again when closed mid-walk and opened again, closes and goes
//! back among the recent folders, `open_folder` gives its tab and chooses it and gives a drive's root its drive's tab,
//! the recent paths are newest first and once whatever their spelling, the network dialog says its errors, drops the
//! answer to an older check and opens a path that answers, a server that wants a password lets Windows ask (closed:
//! no error; refused: said), «Open in a new tab» opens the folder selected or the file's folder, and a scan that ends
//! while DiskDome is not in front is told by Windows. Windows is reached through fakes only: no picker, no server, no
//! notification.

#![cfg(feature = "kit")]

mod support;

use std::cell::RefCell;
use std::path::{MAIN_SEPARATOR, Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};

use diskdome_platform::elevated::Owner;
use diskdome_platform::network::Reach;
use diskdome_ui::commands::{self, Command};
use diskdome_ui::folder_scan::{self, Shell};
use diskdome_ui::generated::{
    Drive, DriveKind, DriveScanState, DrivesApi, MainWindow, NetworkApi, NetworkProblem, ScanApi,
    ScanMode, WindowApi,
};
use diskdome_ui::{drives, explore, notices, scan, settings};
use dome_ui_headless::Headless;
use slint::{ComponentHandle, Model};
use support::scan::{open_main, scan_to_the_end, tab, wait_until};

/// A folder of the fake D:.
const FOLDER: &str = r"D:\Projects\emu-dome";
/// The place in the bar of the first path opened: after Start, C: and D:.
const OPENED_PLACE: i32 = 3;
/// A network path, and the share it names.
const SHARE: &str = r"\\nas\foto";
/// «Users» in the fake walk's tree (`support::scan::found`), in the order its entries were pushed.
const USERS: u32 = 1;
/// «photo.jpg» in «Users».
const PHOTO: u32 = 2;

fn tabs(window: &MainWindow) -> usize {
    window.global::<DrivesApi>().get_tabs().row_count()
}

/// The network dialog opened by «Network path…», and «Analyze» on `typed`.
fn analyze(headless: &mut Headless, window: &MainWindow, typed: &str) {
    window.global::<DrivesApi>().invoke_network_path_requested();
    let api = window.global::<NetworkApi>();
    assert!(api.get_shown(), "«Network path…» opens the dialog");
    api.set_path(typed.into());
    api.invoke_analyze_requested(typed.into());
    headless.settle();
}

/// A folder opened in its tab is walked from its own path, even with the drive's index chosen, and leaves no saved
/// summary, where a drive read to its end leaves one (§ 6.16, § 4.8, decision of 2026-12-27).
#[test]
fn a_folder_tab_is_walked_and_leaves_no_summary() {
    let (mut headless, window, walks) = open_main();
    // The walk's root as `scan` writes it, with this OS's separator (macOS runs these tests too).
    let drive_root = PathBuf::from(format!("C:{MAIN_SEPARATOR}"));
    scan_to_the_end(&mut headless, &window, 0);
    wait_until(&mut headless, || walks.finished().contains(&drive_root));
    assert_eq!(
        walks.saved(),
        [drive_root],
        "C: read to its end leaves a summary"
    );

    window.global::<ScanApi>().set_mode(ScanMode::Index);
    drives::open_folder(&window, Path::new(FOLDER));
    let at = OPENED_PLACE as usize - 1;
    let folder_root = PathBuf::from(FOLDER);
    wait_until(&mut headless, || walks.finished().contains(&folder_root));
    let folder = tab(&window, at);
    assert_eq!(folder.kind, DriveKind::Folder);
    assert_eq!(folder.name, "emu-dome");
    assert_eq!(walks.walked().last(), Some(&folder_root));
    assert!(
        !walks.saved().contains(&folder_root),
        "the folder leaves no summary: {:?}",
        walks.saved()
    );
}

/// A folder's tab closed while its walk still runs (a server that hangs) and opened again is walked again: the
/// dropped walk does not stand for the new tab's.
#[test]
fn a_folder_tab_closed_mid_walk_and_opened_again_is_walked_again() {
    let (mut headless, window, walks) = open_main();
    walks.hold();
    drives::open_folder(&window, Path::new(FOLDER));
    headless.settle();
    wait_until(&mut headless, || walks.walked().len() == 1);

    // Closed and opened again before the dropped walk's end is taken.
    window
        .global::<DrivesApi>()
        .invoke_close_requested(OPENED_PLACE);
    drives::open_folder(&window, Path::new(FOLDER));
    walks.open();
    let at = OPENED_PLACE as usize - 1;
    wait_until(&mut headless, || {
        tab(&window, at).state == DriveScanState::Scanned
    });
    assert_eq!(walks.walked().len(), 2, "{:?}", walks.walked());
}

/// § 6.16: a drive's root chosen as a folder is that drive's own tab, never a folder tab: a drive with a tab has it
/// chosen, one of the «+» menu gets its tab as the menu gives it.
#[test]
fn a_drive_root_chosen_as_a_folder_opens_the_drive_tab() {
    let (mut headless, window, walks) = open_main();
    let api = window.global::<DrivesApi>();
    assert_eq!(
        drives::open_folder(&window, Path::new(r"d:\")),
        2,
        "D:'s own tab"
    );
    assert_eq!(tabs(&window), 2);

    api.set_picker_drives(diskdome_ui::model(vec![Drive {
        name: "E:".into(),
        path: r"E:\".into(),
        ..Default::default()
    }]));
    assert_eq!(drives::open_folder(&window, Path::new("E:")), OPENED_PLACE);
    headless.settle();
    let drive = tab(&window, OPENED_PLACE as usize - 1);
    assert_eq!(drive.name, "E:");
    assert_ne!(drive.kind, DriveKind::Folder);
    assert_eq!(
        api.get_picker_drives().row_count(),
        0,
        "out of the «+» menu"
    );
    assert_eq!(api.get_current_index(), OPENED_PLACE);
    assert!(
        walks.walked().is_empty(),
        "a drive's tab opens on its call to action"
    );
    assert!(settings::current(&window).recent_folders.is_empty());
}

/// A folder's tab closes (§ 2.1); it does not go to the «+» menu, as a drive would, but back among the recent folders.
#[test]
fn a_folder_tab_closes_back_among_the_recent_folders() {
    let (mut headless, window, _walks) = open_main();
    drives::open_folder(&window, Path::new(FOLDER));
    headless.settle();
    let api = window.global::<DrivesApi>();
    assert!(tab(&window, OPENED_PLACE as usize - 1).closable);
    assert_eq!(
        api.get_recent().row_count(),
        0,
        "an open folder is not offered again"
    );

    api.invoke_close_requested(OPENED_PLACE);
    headless.settle();
    assert_eq!(tabs(&window), 2, "only C: and D: are left");
    assert_eq!(
        api.get_picker_drives().row_count(),
        0,
        "a folder is no drive of the «+» menu"
    );
    let recent = api.get_recent().row_data(0).expect("a recent folder");
    assert_eq!(
        (recent.name.as_str(), recent.path.as_str()),
        ("emu-dome", FOLDER)
    );
}

/// `open_folder` gives the folder's tab and makes it the current one; the same path again, however spelt, chooses the
/// same tab.
#[test]
fn open_folder_gives_its_tab_and_chooses_it() {
    let (mut headless, window, _walks) = open_main();
    assert_eq!(
        drives::open_folder(&window, Path::new(FOLDER)),
        OPENED_PLACE
    );
    headless.settle();
    let api = window.global::<DrivesApi>();
    assert_eq!(api.get_current_index(), OPENED_PLACE);

    api.set_current_index(1);
    let again = drives::open_folder(&window, Path::new(r"d:\projects\EMU-DOME\"));
    assert_eq!(again, OPENED_PLACE, "the same folder, its own tab");
    assert_eq!(api.get_current_index(), OPENED_PLACE);
    assert_eq!(tabs(&window), 3, "no second tab");
}

/// § 6.16 «Recent»: newest first, each path once, at most five; a network path keeps a list of its own.
#[test]
fn the_recent_paths_are_newest_first_once_each_at_most_five() {
    let (_headless, window, _walks) = open_main();
    for name in ["a", "b", "c", "d", "e", "f"] {
        drives::open_folder(&window, Path::new(&format!(r"D:\{name}")));
    }
    // Not the oldest kept: dropping the cap's last one alone would hide a second copy.
    drives::open_folder(&window, Path::new(r"d:\D"));
    drives::open_network(&window, SHARE);
    let saved = settings::current(&window);
    assert_eq!(
        saved.recent_folders,
        [r"D:\d", r"D:\f", r"D:\e", r"D:\c", r"D:\b"]
    );
    assert_eq!(saved.recent_network, [SHARE]);
}

/// § 6.17: a drive letter has its own tab, said under the field with its letter; nothing opens.
#[test]
fn the_network_dialog_says_a_drive_letter_is_a_drive() {
    let (mut headless, window, _walks) = open_main();
    analyze(&mut headless, &window, r"z:\foto");
    let api = window.global::<NetworkApi>();
    assert_eq!(api.get_problem(), NetworkProblem::DriveLetter);
    assert_eq!(api.get_problem_drive(), "Z:");
    assert!(api.get_shown(), "the dialog stays open");
    assert_eq!(tabs(&window), 2);
}

/// § 6.17: a path without `\\server\share` at its start is no network path.
#[test]
fn the_network_dialog_says_a_path_without_two_backslashes_is_not_a_network_path() {
    let (mut headless, window, _walks) = open_main();
    analyze(&mut headless, &window, r"nas\foto");
    let api = window.global::<NetworkApi>();
    assert_eq!(api.get_problem(), NetworkProblem::NotNetwork);
    assert!(api.get_shown());
    assert_eq!(tabs(&window), 2);
}

/// § 6.17, § 6.14 `NetworkUnreachable`: a server that does not answer is said under the field, «Analyze» free again.
#[test]
fn the_network_dialog_says_a_server_does_not_answer() {
    let (mut headless, window, _walks) = open_main();
    folder_scan::use_shell(Shell {
        reach: Arc::new(|_: &Path| Reach::Unreachable),
        ..Shell::silent()
    });
    analyze(&mut headless, &window, SHARE);
    let api = window.global::<NetworkApi>();
    wait_until(&mut headless, || {
        api.get_problem() == NetworkProblem::Unreachable
    });
    assert!(!api.get_checking(), "«Analyze» no longer waits");
    assert!(api.get_shown());
    assert_eq!(tabs(&window), 2, "nothing opens");
}

/// § 6.17: a path that answers opens in a closable tab with the network icon, scanned at once, and the dialog closes.
#[test]
fn a_network_path_that_answers_opens_in_its_tab() {
    let (mut headless, window, walks) = open_main();
    analyze(&mut headless, &window, SHARE);
    let api = window.global::<NetworkApi>();
    wait_until(&mut headless, || !api.get_shown());
    let share = tab(&window, 2);
    assert_eq!(
        (share.kind, share.name.as_str()),
        (DriveKind::Network, "foto")
    );
    wait_until(&mut headless, || {
        walks.walked().last() == Some(&PathBuf::from(SHARE))
    });
}

/// § 6.17, rule 4: a server that wants a user name and password lets Windows ask in its own dialog while the info
/// bar says so; signed in, the path opens.
#[test]
fn a_server_that_wants_a_password_lets_windows_ask() {
    let (mut headless, window, _walks) = open_main();
    // Windows' dialog stays open until the test answers it.
    let (answer, answered) = channel::<()>();
    let answered = Mutex::new(answered);
    folder_scan::use_shell(Shell {
        reach: Arc::new(|_: &Path| Reach::NeedsSignIn),
        sign_in: Arc::new(move |_: Option<Owner>, _: &Path| {
            if answered
                .lock()
                .expect("the dialog's answer")
                .recv()
                .is_err()
            {
                return Reach::NeedsSignIn;
            }
            Reach::Reachable
        }),
        ..Shell::silent()
    });
    analyze(&mut headless, &window, SHARE);
    let api = window.global::<NetworkApi>();
    wait_until(&mut headless, || api.get_signing_in());
    assert!(api.get_checking(), "«Analyze» waits for Windows' dialog");
    assert_eq!(tabs(&window), 2, "nothing opens before the answer");

    answer.send(()).expect("the dialog is waiting");
    wait_until(&mut headless, || !api.get_shown());
    assert_eq!(tab(&window, 2).name, "foto");
}

/// § 6.17, rule 4: Windows' dialog closed by the user leaves no error under the field and «Analyze» free again.
#[test]
fn windows_dialog_closed_leaves_no_error_and_analyze_free() {
    let (mut headless, window, _walks) = open_main();
    folder_scan::use_shell(Shell {
        reach: Arc::new(|_: &Path| Reach::NeedsSignIn),
        sign_in: Arc::new(|_: Option<Owner>, _: &Path| Reach::SignInClosed),
        ..Shell::silent()
    });
    analyze(&mut headless, &window, SHARE);
    let api = window.global::<NetworkApi>();
    wait_until(&mut headless, || {
        !api.get_checking() && !api.get_signing_in()
    });
    assert_eq!(api.get_problem(), NetworkProblem::None);
    assert!(api.get_shown(), "the dialog stays, the path still in it");
    assert_eq!(api.get_path(), SHARE);
    assert_eq!(tabs(&window), 2);
}

/// § 6.17: an account Windows' dialog gave and the server refused is said under the field; no second dialog.
#[test]
fn an_account_refused_after_signing_in_is_said_under_the_field() {
    let (mut headless, window, _walks) = open_main();
    folder_scan::use_shell(Shell {
        reach: Arc::new(|_: &Path| Reach::NeedsSignIn),
        sign_in: Arc::new(|_: Option<Owner>, _: &Path| Reach::Denied),
        ..Shell::silent()
    });
    analyze(&mut headless, &window, SHARE);
    let api = window.global::<NetworkApi>();
    wait_until(&mut headless, || {
        api.get_problem() == NetworkProblem::Denied
    });
    assert!(!api.get_checking() && !api.get_signing_in());
}

/// § 6.17: Windows already connected to the server with another account (its error 1219) has its own words, not «does
/// not answer».
#[test]
fn another_account_already_connected_is_said_under_the_field() {
    let (mut headless, window, _walks) = open_main();
    folder_scan::use_shell(Shell {
        reach: Arc::new(|_: &Path| Reach::OtherAccount),
        ..Shell::silent()
    });
    analyze(&mut headless, &window, SHARE);
    let api = window.global::<NetworkApi>();
    wait_until(&mut headless, || {
        api.get_problem() == NetworkProblem::OtherAccount
    });
    assert!(!api.get_checking());
}

thread_local! {
    // A fake server's check sets it on the check's worker thread: dropped as the thread ends, after the worker handed its
    // answer over.
    static WORKER_END: RefCell<Option<WorkerEnd>> = const { RefCell::new(None) };
}

/// Tells the test that a check's worker thread ended.
struct WorkerEnd(Sender<()>);

impl Drop for WorkerEnd {
    fn drop(&mut self) {
        // The test may have stopped listening.
        self.0.send(()).ok();
    }
}

/// The answer to a check the user left (Cancel, then «Analyze» again on the same path) is dropped: only the last
/// check's answer reaches the field.
#[test]
fn the_answer_to_an_older_check_is_dropped() {
    let (mut headless, window, _walks) = open_main();
    let (answer, answers) = channel::<Reach>();
    let answers = Mutex::new(answers);
    let (ended, heard) = channel::<()>();
    let (waiting, first_waits) = channel::<()>();
    folder_scan::use_shell(Shell {
        reach: Arc::new(move |_: &Path| {
            // The check holding the answers' lock gets the next answer: the test sends it once the first one waits.
            let answers = answers.lock().expect("the server's answers");
            waiting.send(()).ok();
            let answer = answers.recv().unwrap_or(Reach::Unreachable);
            drop(answers);
            // The test hears the check's worker end, past handing its answer over.
            WORKER_END.set(Some(WorkerEnd(ended.clone())));
            answer
        }),
        ..Shell::silent()
    });
    analyze(&mut headless, &window, SHARE);
    first_waits
        .recv()
        .expect("the first check waits for its answer");
    let api = window.global::<NetworkApi>();
    api.set_shown(false);
    analyze(&mut headless, &window, SHARE);

    answer
        .send(Reach::Unreachable)
        .expect("the first check waits");
    heard.recv().expect("the first check's worker ended");
    // Its answer was handed over: two polls take it if it were taken.
    headless.wait(scan::POLL);
    headless.wait(scan::POLL);
    assert_eq!(
        api.get_problem(),
        NetworkProblem::None,
        "the older answer is dropped"
    );
    assert!(
        api.get_checking(),
        "«Analyze» still waits for the last check"
    );

    answer.send(Reach::Reachable).expect("the last check waits");
    wait_until(&mut headless, || !api.get_shown());
    assert_eq!(tab(&window, 2).name, "foto");
}

/// § 6.16: «Open in a new tab» on a folder of C:'s scan opens it in a tab of its own.
#[test]
fn open_in_a_new_tab_opens_the_folder_selected() {
    let (mut headless, window, walks) = open_main();
    scan_to_the_end(&mut headless, &window, 0);
    explore::select(&window, "C:", &[USERS]);
    headless.settle();
    commands::run(&window, Command::OpenInNewTab);
    headless.settle();
    let users = tab(&window, 2);
    assert_eq!(
        (users.kind, users.name.as_str()),
        (DriveKind::Folder, "Users")
    );
    assert_eq!(
        window.global::<DrivesApi>().get_current_index(),
        OPENED_PLACE
    );
    wait_until(&mut headless, || {
        walks
            .walked()
            .last()
            .is_some_and(|root| root.ends_with("Users"))
    });
}

/// § 6.16: «Open in a new tab» on a file opens the folder that holds it.
#[test]
fn open_in_a_new_tab_on_a_file_opens_its_folder() {
    let (mut headless, window, _walks) = open_main();
    scan_to_the_end(&mut headless, &window, 0);
    explore::select(&window, "C:", &[PHOTO]);
    headless.settle();
    commands::run(&window, Command::OpenInNewTab);
    headless.settle();
    let users = tab(&window, 2);
    assert_eq!(
        (users.kind, users.name.as_str()),
        (DriveKind::Folder, "Users")
    );
    assert!(users.path.ends_with("Users"), "{}", users.path);
}

/// § 6.16 «Recent»: a path opened again in another spelling after its tab closed is still one recent folder.
#[test]
fn a_path_opened_again_in_another_spelling_is_one_recent_folder() {
    let (mut headless, window, _walks) = open_main();
    drives::open_folder(&window, Path::new(FOLDER));
    headless.settle();
    window
        .global::<DrivesApi>()
        .invoke_close_requested(OPENED_PLACE);
    headless.settle();
    drives::open_folder(&window, Path::new(r"d:\projects\EMU-DOME\"));
    assert_eq!(
        settings::current(&window).recent_folders,
        [r"d:\projects\EMU-DOME\"]
    );
}

/// § 6.17: a scan that ends while DiskDome is not the window in front is also told by Windows' notification, in the
/// notice's words; in front, the window's own notice is enough.
#[test]
fn a_scan_that_ends_behind_another_window_is_told_by_windows() {
    let (mut headless, window, _walks) = open_main();
    let heard = Rc::new(RefCell::new(Vec::<String>::new()));
    let told = Rc::clone(&heard);
    notices::use_notifier(Box::new(move |_: Option<Owner>, text: &str| {
        told.borrow_mut().push(text.to_owned());
    }));
    scan_to_the_end(&mut headless, &window, 0);
    assert!(
        heard.borrow().is_empty(),
        "in front: no Windows notification"
    );

    window.global::<WindowApi>().set_active(false);
    scan_to_the_end(&mut headless, &window, 1);
    let heard = heard.borrow();
    assert_eq!(heard.len(), 1, "{heard:?}");
    assert!(heard[0].starts_with("Analysis of D: complete"), "{heard:?}");
}

/// #339 (UAT step 1), § 6.1, rule 3: an item inside C:'s Windows folder, selected, is a system item on the bar.
#[cfg(windows)]
#[test]
fn an_item_inside_the_windows_folder_is_a_system_item() {
    use diskdome_ui::generated::SelectionApi;
    use support::scan::{WINDOWS, found_with_windows};
    let (mut headless, window, _ops, drive) = support::file_ops::scanned_with(found_with_windows);
    // «explorer.exe», the first entry after Windows in the tree.
    support::scan::select(&mut headless, &window, &drive, &[WINDOWS + 1]);
    assert_eq!(window.global::<SelectionApi>().get_system(), 1);
}

/// #339 (UAT steps 2–3), rule 3: C:'s Windows folder opened in a tab as `\\?\C:\Windows` is still Windows: F2 on an
/// item there asks a second time, and «Cancel» renames nothing.
#[cfg(windows)]
#[test]
fn a_folder_tab_of_windows_spelled_verbatim_asks_twice_before_a_rename() {
    use diskdome_ui::generated::{RenameApi, SystemApi, SystemAsk};
    use support::file_ops::{FakeOps, done};
    use support::scan::USERS_ROW;
    let (mut headless, window, _walks) = open_main();
    drives::open_folder(&window, Path::new(r"\\?\C:\Windows"));
    wait_until(&mut headless, || {
        tab(&window, 2).state == DriveScanState::Scanned
    });
    headless.settle();
    let ops = FakeOps::install();
    let drive = tab(&window, 2).name.to_string();
    support::scan::select(&mut headless, &window, &drive, &[USERS]);
    commands::run(&window, Command::Rename);
    headless.settle();
    window
        .global::<RenameApi>()
        .invoke_committed(USERS_ROW, "Homes".into());
    let system = window.global::<SystemApi>();
    assert!(system.get_shown(), "the second question");
    assert_eq!(system.get_ask(), SystemAsk::Rename);
    system.invoke_answered(false);
    done(&mut headless);
    assert!(ops.renamed().is_empty(), "Cancel renames nothing");
}
