//! A fake of the app's shell and clipboard (`diskdome_ui::context_menu::Shell`) that only writes down what it is asked:
//! no window opens and the session's clipboard is never touched (the selection's verbs, Statistics' «Copy the numbers»,
//! the Overview's tools of Windows);
//! and one whose every verb fails with a given cause (§ 6.14).

// Each test file that includes this module uses only part of it.
#![allow(dead_code)]

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use diskdome_platform::clipboard::ClipEffect;
use diskdome_platform::shell::ShellError;
use diskdome_platform::windows_tools::WindowsTool;
use diskdome_ui::context_menu::{self, Shell};

/// What the fake shell was asked: the paths opened, the texts put on the clipboard and Windows' tools opened.
#[derive(Default)]
pub struct Heard {
    pub opened: Vec<PathBuf>,
    pub texts: Vec<String>,
    pub tools: Vec<WindowsTool>,
}

/// Gives the window a shell that only writes down what it is asked, and what it heard.
pub fn fake_shell() -> Rc<RefCell<Heard>> {
    let heard = Rc::new(RefCell::new(Heard::default()));
    let opened = Rc::clone(&heard);
    let texts = Rc::clone(&heard);
    let tools = Rc::clone(&heard);
    context_menu::use_shell(Shell {
        open: Box::new(move |path: &Path| {
            opened.borrow_mut().opened.push(path.to_path_buf());
            Ok(())
        }),
        show_in_explorer: Box::new(|_: &[PathBuf]| Ok(())),
        properties: Box::new(|_: &Path| Ok(())),
        open_terminal: Box::new(|_: &Path| Ok(())),
        set_text: Box::new(move |text: &str| {
            texts.borrow_mut().texts.push(text.to_owned());
            Ok(())
        }),
        set_files: Box::new(|_: &[PathBuf], _: ClipEffect| Ok(())),
        open_tool: Box::new(move |tool: WindowsTool| {
            tools.borrow_mut().tools.push(tool);
            true
        }),
    });
    heard
}

/// Gives the window a shell whose every verb fails with `error`.
pub fn failing_shell(error: ShellError) {
    context_menu::use_shell(Shell {
        open: Box::new(move |_: &Path| Err(error)),
        show_in_explorer: Box::new(move |_: &[PathBuf]| Err(error)),
        properties: Box::new(move |_: &Path| Err(error)),
        open_terminal: Box::new(move |_: &Path| Err(error)),
        set_text: Box::new(move |_: &str| Err(error)),
        set_files: Box::new(move |_: &[PathBuf], _: ClipEffect| Err(error)),
        open_tool: Box::new(|_: WindowsTool| false),
    });
}
