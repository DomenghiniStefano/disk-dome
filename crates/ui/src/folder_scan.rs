//! Scanning a folder or a network path (`docs/screens.md` § 6.16, § 6.17; `ui/screens/network-path-dialog.slint`):
//! «Choose a folder…» (Start, the «+» menu, Ctrl+O) asks Windows' folder picker; a recent path opens again; «Network
//! path…» opens its dialog, which checks the path typed (a drive letter, no `\\server\share`, a server that does not
//! answer, refuses the account or knows this user under another one, said as codes the dialog words) and lets Windows
//! ask for a user name and password in its own dialog: DiskDome never sees them nor keeps them (rule 4). The path then
//! opens in its tab (`drives::open_folder`). Windows is reached through the [`Shell`] [`use_shell`] gave: the system's
//! only from the app's `main`, a silent one everywhere else, so no test opens a picker or asks a server. The picker and
//! the server answer on a worker thread; the interface looks for the answer every `scan::POLL`.
//!
//! Not done: a folder dropped on the window (§ 6.16): Slint 1.19's winit backend hands no dropped file to the app.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use diskdome_platform::elevated::Owner;
use diskdome_platform::network::{Reach, share_of};
use diskdome_platform::pickers::FolderStart;
use slint::{ComponentHandle, SharedString, Timer};

use crate::commands::{self, Command};
use crate::generated::{DrivesApi, MainWindow, NetworkApi, NetworkProblem};
use crate::main_window::with_window;
use crate::{drives, model, scan, settings};

/// Windows' folder picker over the app's window, from where it opens: the folder chosen, `None` when cancelled.
pub type PickFolder =
    Arc<dyn Fn(Option<Owner>, FolderStart<'static>) -> Option<PathBuf> + Send + Sync>;
/// Whether a network path answers, nothing asked of the user.
pub type ReachPath = Arc<dyn Fn(&Path) -> Reach + Send + Sync>;
/// Windows' own dialog for a user name and password over the app's window, and what the path answers then.
pub type SignIn = Arc<dyn Fn(Option<Owner>, &Path) -> Reach + Send + Sync>;

/// How the folder and network scans reach Windows. Only the app's `main` gives the system's (`main_window::run`);
/// every other path keeps [`Shell::silent`] unless a test gives its own fake.
pub struct Shell {
    pub pick_folder: PickFolder,
    pub reach: ReachPath,
    pub sign_in: SignIn,
}

impl Shell {
    /// Windows' folder picker and network.
    pub fn system() -> Self {
        use diskdome_platform::{network, pickers};
        Self {
            pick_folder: Arc::new(pickers::pick_folder),
            reach: Arc::new(network::reach),
            sign_in: Arc::new(network::sign_in),
        }
    }

    /// A shell that asks nothing: no folder chosen, every path answers, no sign-in dialog.
    pub fn silent() -> Self {
        Self {
            pick_folder: Arc::new(
                |_: Option<Owner>, _: FolderStart<'static>| -> Option<PathBuf> { None },
            ),
            reach: Arc::new(|_: &Path| Reach::Reachable),
            sign_in: Arc::new(|_: Option<Owner>, _: &Path| Reach::SignInClosed),
        }
    }
}

thread_local! {
    // One main window per thread (each test its own): its shell lives on its interface's thread.
    static SHELL: RefCell<Rc<Shell>> = RefCell::new(Rc::new(Shell::silent()));
    // The network check asked last: an answer to an older one (the dialog cancelled and opened again, «Analyze» again)
    // is dropped.
    static REQUEST: Cell<u64> = const { Cell::new(0) };
}

/// Makes `shell` the one this thread's window reaches.
pub fn use_shell(shell: Shell) {
    SHELL.set(Rc::new(shell));
}

fn shell() -> Rc<Shell> {
    SHELL.with_borrow(Rc::clone)
}

/// A new network check: the answers of every older one are dropped from now on.
fn next_request() -> u64 {
    let request = REQUEST.get().wrapping_add(1);
    REQUEST.set(request);
    request
}

/// Wires «Choose a folder…» and Ctrl+O (after `commands::install`, which clears the handlers), the recent paths,
/// «Network path…» and its dialog, and shows the recent paths. The silent shell until `use_shell` gives another.
pub fn install(window: &MainWindow) {
    use_shell(Shell::silent());
    drives::show_recent(window);
    commands::on(Command::OpenFolder, Box::new(choose_folder));

    let api = window.global::<DrivesApi>();
    api.on_choose_folder_requested(with_window(window.as_weak(), choose_folder));
    api.on_network_path_requested(with_window(window.as_weak(), open_dialog));
    let weak = window.as_weak();
    api.on_recent_chosen(move |index| {
        if let Some(window) = weak.upgrade() {
            drives::open_recent(&window, index);
        }
    });

    let network = window.global::<NetworkApi>();
    network.on_browse_requested(with_window(window.as_weak(), browse));
    let weak = window.as_weak();
    network.on_analyze_requested(move |typed| {
        if let Some(window) = weak.upgrade() {
            analyze(&window, typed.trim());
        }
    });
}

/// «Choose a folder…»: Windows' folder picker, where the user last chose; the folder chosen opens in its tab.
fn choose_folder(window: &MainWindow) {
    pick_folder(window, |window, folder| {
        drives::open_folder(window, folder);
    });
}

/// Windows' folder picker over `window`, where the user last chose, on a worker: `then` gets the folder chosen, nothing
/// when none was (Move to…'s «Browse…» too).
pub(crate) fn pick_folder(window: &MainWindow, then: impl FnOnce(&MainWindow, &Path) + 'static) {
    let pick = shell().pick_folder.clone();
    let owner = scan::owner_of(window);
    let weak = window.as_weak();
    on_worker(
        move || pick(owner, FolderStart::Remembered),
        move |chosen| {
            if let (Some(folder), Some(window)) = (chosen, weak.upgrade()) {
                then(&window, &folder);
            }
        },
    );
}

/// «Network path…»: the dialog, empty, with the recent network paths.
fn open_dialog(window: &MainWindow) {
    next_request();
    let api = window.global::<NetworkApi>();
    api.set_path(SharedString::new());
    api.set_problem(NetworkProblem::None);
    api.set_checking(false);
    api.set_signing_in(false);
    let recent = settings::current(window).recent_network;
    api.set_recent(model(
        recent
            .iter()
            .map(|path| SharedString::from(path.as_str()))
            .collect(),
    ));
    api.set_shown(true);
}

/// «Browse the network…»: Windows' folder picker on Network; the folder chosen fills the field.
fn browse(window: &MainWindow) {
    let pick = shell().pick_folder.clone();
    let owner = scan::owner_of(window);
    let weak = window.as_weak();
    on_worker(
        move || pick(owner, FolderStart::Network),
        move |chosen| {
            if let (Some(folder), Some(window)) = (chosen, weak.upgrade()) {
                let api = window.global::<NetworkApi>();
                api.set_path(folder.display().to_string().into());
                api.set_problem(NetworkProblem::None);
            }
        },
    );
}

/// A network path as typed that cannot be one (§ 6.17), before its server is asked: the problem, and for a drive
/// letter the letter («Z:»). `None` for a path to ask.
pub fn check(typed: &str) -> Option<(NetworkProblem, String)> {
    let mut chars = typed.chars();
    if let (Some(letter), Some(':')) = (chars.next(), chars.next())
        && letter.is_ascii_alphabetic()
    {
        return Some((
            NetworkProblem::DriveLetter,
            format!("{}:", letter.to_ascii_uppercase()),
        ));
    }
    if share_of(typed).is_none() {
        return Some((NetworkProblem::NotNetwork, String::new()));
    }
    None
}

/// «Analyze»: the path typed is checked, then its server asked on a worker; «Analyze» waits meanwhile.
fn analyze(window: &MainWindow, typed: &str) {
    let api = window.global::<NetworkApi>();
    if let Some((problem, drive)) = check(typed) {
        api.set_problem(problem);
        api.set_problem_drive(drive.into());
        return;
    }
    api.set_problem(NetworkProblem::None);
    api.set_checking(true);
    let reach = shell().reach.clone();
    ask(window, next_request(), typed, move |_, path| reach(path));
}

/// Asks `question` of the path `typed` on a worker, the app's window its owner, and hands the answer to [`answered`].
fn ask(
    window: &MainWindow,
    request: u64,
    typed: &str,
    question: impl FnOnce(Option<Owner>, &Path) -> Reach + Send + 'static,
) {
    let owner = scan::owner_of(window);
    let path = PathBuf::from(typed);
    let weak = window.as_weak();
    let asked = typed.to_owned();
    on_worker(
        move || question(owner, &path),
        move |answer| {
            if let Some(window) = weak.upgrade() {
                answered(&window, request, &asked, answer);
            }
        },
    );
}

/// What the server of `asked` answered to the check `request`: it opens in its tab and the dialog closes; it does not
/// answer, refuses the account or knows this user under another one (the error under the field); or it wants a user
/// name and password, which Windows then asks in its own dialog, whose answer comes back here: one still asked for is a
/// refusal (`network::signed_in`), the dialog closed by the user leaves the field theirs and «Analyze» free again. The
/// answer to an older check, or for a dialog closed or a path no longer in the field, is dropped.
fn answered(window: &MainWindow, request: u64, asked: &str, answer: Reach) {
    if request != REQUEST.get() {
        return;
    }
    let api = window.global::<NetworkApi>();
    let signing_in = api.get_signing_in();
    api.set_checking(false);
    api.set_signing_in(false);
    if !api.get_shown() || api.get_path().trim() != asked {
        return;
    }
    let problem = match answer {
        Reach::Reachable => {
            api.set_shown(false);
            drives::open_network(window, asked);
            return;
        }
        Reach::NeedsSignIn if !signing_in => {
            api.set_checking(true);
            api.set_signing_in(true);
            let sign_in = shell().sign_in.clone();
            ask(window, request, asked, move |owner, path| {
                sign_in(owner, path)
            });
            return;
        }
        Reach::SignInClosed => return,
        Reach::Unreachable => NetworkProblem::Unreachable,
        Reach::NeedsSignIn | Reach::Denied => NetworkProblem::Denied,
        Reach::OtherAccount => NetworkProblem::OtherAccount,
    };
    api.set_problem(problem);
}

/// Runs `work` on a worker thread, then `then` with its answer on the interface's thread.
pub(crate) fn on_worker<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
    then: impl FnOnce(T) + 'static,
) {
    let (sender, receiver) = channel();
    std::thread::spawn(move || {
        if sender.send(work()).is_err() {
            eprintln!("folder scan: the window closed before Windows answered");
        }
    });
    wait_for(receiver, then);
}

/// Looks for the worker's answer every `scan::POLL` until it comes.
fn wait_for<T: 'static>(receiver: Receiver<T>, then: impl FnOnce(T) + 'static) {
    Timer::single_shot(scan::POLL, move || match receiver.try_recv() {
        Ok(answer) => then(answer),
        Err(TryRecvError::Empty) => wait_for(receiver, then),
        Err(TryRecvError::Disconnected) => {
            eprintln!("folder scan: the worker ended without an answer")
        }
    });
}

#[cfg(test)]
mod tests {
    use super::check;
    use crate::generated::NetworkProblem;

    /// § 6.17: a drive letter has its own tab, a path without `\\server\share` is no network path.
    #[test]
    fn a_path_typed_is_checked_before_its_server_is_asked() {
        assert_eq!(
            check(r"z:\foto"),
            Some((NetworkProblem::DriveLetter, "Z:".to_owned()))
        );
        assert_eq!(
            check("Z:"),
            Some((NetworkProblem::DriveLetter, "Z:".to_owned()))
        );
        assert_eq!(
            check(r"nas\foto"),
            Some((NetworkProblem::NotNetwork, String::new()))
        );
        assert_eq!(
            check(r"\\nas"),
            Some((NetworkProblem::NotNetwork, String::new())),
            "a server alone names no share"
        );
        assert_eq!(check(r"\\nas\foto"), None);
        assert_eq!(check(r"\\nas\foto\2024"), None);
    }
}
