//! A fake of the app's shell and clipboard (`diskdome_ui::context_menu::Shell`) that only writes down what it is asked:
//! no window opens and the session's clipboard is never touched (the selection's verbs, Statistics' «Copy the numbers»).

// Each test file that includes this module uses only part of it.
#![allow(dead_code)]

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use diskdome_platform::clipboard::ClipEffect;
use diskdome_ui::context_menu::{self, Shell};

/// What the fake shell was asked: the paths opened and the texts put on the clipboard.
#[derive(Default)]
pub struct Heard {
    pub opened: Vec<PathBuf>,
    pub texts: Vec<String>,
}

/// Gives the window a shell that only writes down what it is asked, and what it heard.
pub fn fake_shell() -> Rc<RefCell<Heard>> {
    let heard = Rc::new(RefCell::new(Heard::default()));
    let opened = Rc::clone(&heard);
    let texts = Rc::clone(&heard);
    context_menu::use_shell(Shell {
        open: Box::new(move |path: &Path| {
            opened.borrow_mut().opened.push(path.to_path_buf());
            true
        }),
        show_in_explorer: Box::new(|_: &[PathBuf]| true),
        properties: Box::new(|_: &Path| true),
        open_terminal: Box::new(|_: &Path| true),
        set_text: Box::new(move |text: &str| {
            texts.borrow_mut().texts.push(text.to_owned());
            true
        }),
        set_files: Box::new(|_: &[PathBuf], _: ClipEffect| true),
    });
    heard
}
