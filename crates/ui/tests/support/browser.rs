//! A fake of the browser Help and Report a problem open (`diskdome_ui::commands::Browser`) that only writes down the
//! addresses it is asked to open: no window opens (the commands' and the palette's tests).

// Each test file that includes this module uses only part of it.
#![allow(dead_code)]

use std::cell::RefCell;
use std::rc::Rc;

use diskdome_ui::commands::{self, Browser};

/// Gives the window a browser that only writes down what it is asked to open, on a Windows named `windows`, and the
/// addresses it heard.
pub fn fake_browser(windows: &'static str) -> Rc<RefCell<Vec<String>>> {
    let opened = Rc::new(RefCell::new(Vec::new()));
    let seen = Rc::clone(&opened);
    commands::use_browser(Browser {
        open_url: Box::new(move |url: &str| seen.borrow_mut().push(url.to_owned())),
        windows_version: Box::new(move || windows.to_owned()),
    });
    opened
}
